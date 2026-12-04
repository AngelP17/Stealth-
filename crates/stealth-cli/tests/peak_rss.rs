//! Peak resident set size of the real CLI process, on Linux.
//! Input byte caps are not a measurement of process memory.

#![cfg(target_os = "linux")]

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn png_claiming(width: u32, height: u32) -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(RgbImage::from_pixel(1, 1, Rgb([9, 8, 7])));
    let mut cursor = std::io::Cursor::new(Vec::new());
    image.write_to(&mut cursor, ImageFormat::Png).unwrap();
    let mut file = cursor.into_inner();
    assert_eq!(&file[12..16], b"IHDR");
    file[16..20].copy_from_slice(&width.to_be_bytes());
    file[20..24].copy_from_slice(&height.to_be_bytes());
    let crc = crc32(&file[12..29]);
    file[29..33].copy_from_slice(&crc.to_be_bytes());
    file
}

fn vm_hwm_kib(pid: u32) -> Option<u64> {
    let text = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("VmHWM:") else {
            continue;
        };
        return rest.split_whitespace().next()?.parse().ok();
    }
    None
}

/// Returns `(exit code, peak RSS KiB, stdout)`.
fn run_measured(args: &[&str]) -> (i32, u64, Vec<u8>) {
    let binary = env!("CARGO_BIN_EXE_stealth");
    if Path::new("/usr/bin/time").is_file() {
        let rss_file = std::env::temp_dir().join(format!(
            "stealth-rss-{}-{}.txt",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_file(&rss_file);
        let output = Command::new("/usr/bin/time")
            .args(["-f", "%M", "-o"])
            .arg(&rss_file)
            .arg("--")
            .arg(binary)
            .args(args)
            .output()
            .expect("GNU time failed to launch");
        let rss_text = fs::read_to_string(&rss_file).unwrap_or_default();
        let _ = fs::remove_file(&rss_file);
        let peak = rss_text
            .lines()
            .rev()
            .find_map(|line| line.trim().parse::<u64>().ok())
            .expect("GNU time did not report VmHWM");
        return (output.status.code().expect("signaled"), peak, output.stdout);
    }

    let mut child = Command::new(binary)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to launch stealth");
    let pid = child.id();
    let mut stdout = child.stdout.take().expect("stdout");
    let mut stderr = child.stderr.take().expect("stderr");
    let stdout_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).ok();
        buf
    });
    let stderr_thread = thread::spawn(move || {
        let mut buf = Vec::new();
        stderr.read_to_end(&mut buf).ok();
        buf
    });
    let started = Instant::now();
    let mut peak = 0u64;
    let status = loop {
        if let Some(hwm) = vm_hwm_kib(pid) {
            peak = peak.max(hwm);
        }
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            panic!("stealth did not exit while measuring RSS");
        }
        thread::sleep(Duration::from_millis(1));
    };
    let _ = stderr_thread.join();
    let stdout = stdout_thread.join().unwrap();
    assert!(peak > 0, "VmHWM was never observed");
    (status.code().expect("signaled"), peak, stdout)
}

#[test]
fn small_cli_run_records_process_rss_above_the_input_size() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("small.png");
    let image = DynamicImage::ImageRgb8(RgbImage::from_fn(64, 48, |x, y| {
        Rgb([(x * 3) as u8, (y * 5) as u8, 40])
    }));
    image.save_with_format(&input, ImageFormat::Png).unwrap();
    let input_len = fs::metadata(&input).unwrap().len();
    let out_dir = dir.path().join("out");
    let (code, peak_kib, stdout) = run_measured(&[
        input.to_str().unwrap(),
        "--target-size",
        "500000",
        "--format",
        "png",
        "--out-dir",
        out_dir.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stdout));
    let report: serde_json::Value = serde_json::from_slice(&stdout).unwrap();
    let output_bytes = report["report"]["output_bytes"].as_u64().unwrap();
    assert!(output_bytes <= 500_000);
    assert!(
        peak_kib * 1024 > input_len,
        "peak RSS {peak_kib} KiB is not larger than the {input_len}-byte input"
    );
    assert!(
        peak_kib < 256 * 1024,
        "small-image peak RSS {peak_kib} KiB is unexpectedly large"
    );
    let produced = fs::read(report["output"].as_str().unwrap()).unwrap();
    assert_eq!(produced.len() as u64, output_bytes);
}

#[test]
fn hostile_dimension_header_does_not_allocate_the_claimed_image() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("bomb.png");
    let bytes = png_claiming(100_000, 100_000);
    let mut file = fs::File::create(&input).unwrap();
    file.write_all(&bytes).unwrap();
    let out_dir = dir.path().join("out");
    let (code, peak_kib, _) = run_measured(&[
        input.to_str().unwrap(),
        "--target-size",
        "100000",
        "--format",
        "png",
        "--out-dir",
        out_dir.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 1);
    assert!(!out_dir.join("bomb.stealth.png").exists());
    // 100000² RGB would be tens of gigabytes. A few dozen mebibytes means the process
    // rejected the header instead of materializing it. Debug allocator overhead is included.
    assert!(
        peak_kib > 512,
        "peak RSS {peak_kib} KiB does not look like a real process"
    );
    assert!(
        peak_kib < 64 * 1024,
        "hostile header peak RSS {peak_kib} KiB suggests the claimed image was allocated"
    );
}
