//! End-to-end tests of the `stealth` binary: exit codes, no-clobber publication,
//! batch behavior and failure hygiene. Fixtures are generated in code.

use image::{DynamicImage, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use serde_json::Value;
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn stealth<I, S>(args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    Command::new(env!("CARGO_BIN_EXE_stealth"))
        .args(args)
        .output()
        .expect("failed to launch stealth")
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("terminated by signal")
}

fn noisy(width: u32, height: u32, seed: u32) -> DynamicImage {
    DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        let h = (x ^ seed).wrapping_mul(2654435761) ^ y.wrapping_mul(40503) ^ (x * y);
        Rgb([h as u8, (h >> 8) as u8, (h >> 16) as u8])
    }))
}

fn write_image(path: &Path, image: &DynamicImage, format: ImageFormat) {
    image.save_with_format(path, format).unwrap();
}

fn json_lines(output: &Output) -> Vec<Value> {
    String::from_utf8(output.stdout.clone())
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).expect("each stdout line is JSON"))
        .collect()
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

struct Workspace {
    _guard: tempfile::TempDir,
    root: PathBuf,
}

fn workspace() -> Workspace {
    let guard = tempfile::tempdir().unwrap();
    let root = guard.path().to_path_buf();
    Workspace {
        _guard: guard,
        root,
    }
}

#[test]
fn success_writes_a_decodable_file_within_target() {
    let ws = workspace();
    let input = ws.root.join("photo.png");
    write_image(&input, &noisy(160, 120, 1), ImageFormat::Png);
    let out_dir = ws.root.join("out");

    let result = stealth([
        input.as_os_str(),
        "--target-size".as_ref(),
        "20KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
        "--json".as_ref(),
    ]);
    assert_eq!(
        code(&result),
        0,
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let lines = json_lines(&result);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["status"], "ok");
    assert!(lines[0]["report"]["attempts"].as_u64().unwrap() >= 1);

    let output = out_dir.join("photo.stealth.jpg");
    let size = fs::metadata(&output).unwrap().len();
    assert!(size <= 20_000, "{size} bytes exceeds the 20KB ceiling");
    assert_eq!(lines[0]["report"]["output_bytes"].as_u64().unwrap(), size);
    assert!(image::open(&output).is_ok());
    assert_eq!(
        names(&out_dir),
        ["photo.stealth.jpg"],
        "no stray temp files"
    );
}

#[test]
fn human_output_is_plain_text_without_json_quoting() {
    let ws = workspace();
    let input = ws.root.join("a.png");
    write_image(&input, &noisy(64, 64, 2), ImageFormat::Png);
    let result = stealth([
        input.as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        ws.root.join("o").as_os_str(),
    ]);
    assert_eq!(code(&result), 0);
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains(" -> "), "{text}");
    assert!(
        !text.contains('"'),
        "human output must not contain JSON quoting: {text}"
    );
}

#[test]
fn existing_output_is_never_overwritten() {
    let ws = workspace();
    let input = ws.root.join("a.png");
    write_image(&input, &noisy(64, 64, 3), ImageFormat::Png);
    let out_dir = ws.root.join("out");
    fs::create_dir(&out_dir).unwrap();
    let existing = out_dir.join("a.stealth.jpg");
    fs::write(&existing, b"precious").unwrap();

    let result = stealth([
        input.as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
    ]);
    assert_eq!(code(&result), 1);
    assert!(String::from_utf8_lossy(&result.stderr).contains("already exists"));
    assert_eq!(fs::read(&existing).unwrap(), b"precious");
    assert_eq!(
        names(&out_dir),
        ["a.stealth.jpg"],
        "no temp file left behind"
    );
}

#[test]
fn unreachable_target_fails_without_creating_any_output() {
    let ws = workspace();
    let input = ws.root.join("a.png");
    write_image(&input, &noisy(128, 128, 4), ImageFormat::Png);
    let out_dir = ws.root.join("out");
    let result = stealth([
        input.as_os_str(),
        "--target-size".as_ref(),
        "50B".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
        "--json".as_ref(),
    ]);
    assert_eq!(code(&result), 1);
    let lines = json_lines(&result);
    assert_eq!(lines[0]["status"], "error");
    assert!(lines[0]["error"].as_str().unwrap().contains("infeasible"));
    assert!(names(&out_dir).is_empty(), "{:?}", names(&out_dir));
}

#[test]
fn mixed_batch_reports_in_sorted_order_and_keeps_successes() {
    let ws = workspace();
    let dir = ws.root.join("in");
    fs::create_dir(&dir).unwrap();
    write_image(&dir.join("a_good.png"), &noisy(96, 96, 5), ImageFormat::Png);
    fs::write(
        dir.join("b_corrupt.jpg"),
        b"\xff\xd8\xff\xe0 definitely not a jpeg",
    )
    .unwrap();
    write_image(
        &dir.join("c_good.jpg"),
        &noisy(96, 96, 6),
        ImageFormat::Jpeg,
    );
    fs::write(dir.join("notes.txt"), b"ignored").unwrap();
    fs::create_dir(dir.join("nested")).unwrap();
    write_image(
        &dir.join("nested").join("d.png"),
        &noisy(32, 32, 7),
        ImageFormat::Png,
    );
    let out_dir = ws.root.join("out");

    let result = stealth([
        dir.as_os_str(),
        "--target-size".as_ref(),
        "30KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
        "--jobs".as_ref(),
        "4".as_ref(),
        "--json".as_ref(),
    ]);
    assert_eq!(code(&result), 1, "one input failed");
    let lines = json_lines(&result);
    let summary: Vec<_> = lines
        .iter()
        .map(|l| {
            (
                Path::new(l["input"].as_str().unwrap())
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
                l["status"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("a_good.png".to_string(), "ok".to_string()),
            ("b_corrupt.jpg".to_string(), "error".to_string()),
            ("c_good.jpg".to_string(), "ok".to_string()),
        ],
        "sorted, non-recursive, unsupported extensions skipped"
    );
    assert_eq!(
        names(&out_dir),
        ["a_good.stealth.jpg", "c_good.stealth.jpg"]
    );
    for name in names(&out_dir) {
        assert!(fs::metadata(out_dir.join(&name)).unwrap().len() <= 30_000);
        assert!(image::open(out_dir.join(&name)).is_ok());
    }
}

#[test]
fn output_name_collisions_abort_before_writing_anything() {
    let ws = workspace();
    write_image(&ws.root.join("a.png"), &noisy(32, 32, 8), ImageFormat::Png);
    write_image(&ws.root.join("a.jpg"), &noisy(32, 32, 9), ImageFormat::Jpeg);
    let out_dir = ws.root.join("out");
    let result = stealth([
        ws.root.join("a.png").as_os_str(),
        ws.root.join("a.jpg").as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
    ]);
    assert_eq!(code(&result), 2);
    assert!(String::from_utf8_lossy(&result.stderr).contains("collision"));
    assert!(
        !out_dir.exists(),
        "collision is detected before the output dir is created"
    );
}

#[test]
fn invalid_arguments_exit_with_code_two_and_write_nothing() {
    let ws = workspace();
    let input = ws.root.join("a.png");
    write_image(&input, &noisy(32, 32, 10), ImageFormat::Png);
    let out_dir = ws.root.join("out");
    let base = |extra: &[&str]| {
        let mut args: Vec<&OsStr> =
            vec![input.as_os_str(), "--out-dir".as_ref(), out_dir.as_os_str()];
        args.extend(extra.iter().map(|s| OsStr::new(*s)));
        stealth(args)
    };
    for extra in [
        &["--target-size", "0"][..],
        &["--target-size", "1.5MB"],
        &["--target-size", "10XB"],
        &[
            "--target-size",
            "10KB",
            "--min-quality",
            "90",
            "--max-quality",
            "50",
        ],
        &["--target-size", "10KB", "--min-quality", "0"],
        &["--target-size", "10KB", "--jobs", "5"],
        &["--target-size", "10KB", "--min-short-edge", "0"],
        &[],
    ] {
        let result = base(extra);
        assert_eq!(
            code(&result),
            2,
            "args {extra:?}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
    let missing = stealth([
        ws.root.join("nope.png").as_os_str(),
        "--target-size".as_ref(),
        "10KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
    ]);
    assert_eq!(code(&missing), 2);
    let empty_dir = ws.root.join("empty");
    fs::create_dir(&empty_dir).unwrap();
    let nothing = stealth([
        empty_dir.as_os_str(),
        "--target-size".as_ref(),
        "10KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
    ]);
    assert_eq!(code(&nothing), 2);
    assert!(!out_dir.exists());
}

#[test]
fn transparency_is_refused_for_jpeg_unless_flattened() {
    let ws = workspace();
    let input = ws.root.join("t.png");
    write_image(
        &input,
        &DynamicImage::ImageRgba8(RgbaImage::from_pixel(32, 32, Rgba([5, 100, 200, 80]))),
        ImageFormat::Png,
    );
    let out_dir = ws.root.join("out");
    let run = |extra: &[&str]| {
        let mut args: Vec<&OsStr> = vec![
            input.as_os_str(),
            "--target-size".as_ref(),
            "50KB".as_ref(),
            "--out-dir".as_ref(),
            out_dir.as_os_str(),
            "--json".as_ref(),
        ];
        args.extend(extra.iter().map(|s| OsStr::new(*s)));
        stealth(args)
    };
    let refused = run(&[]);
    assert_eq!(code(&refused), 1);
    assert!(json_lines(&refused)[0]["error"]
        .as_str()
        .unwrap()
        .contains("transparency"));
    assert!(names(&out_dir).is_empty());

    let flattened = run(&["--flatten-alpha"]);
    assert_eq!(code(&flattened), 0);
    assert_eq!(json_lines(&flattened)[0]["report"]["flattened_alpha"], true);

    let webp_dir = ws.root.join("webp");
    let webp = stealth([
        input.as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--format".as_ref(),
        "webp".as_ref(),
        "--out-dir".as_ref(),
        webp_dir.as_os_str(),
    ]);
    assert_eq!(code(&webp), 0);
    assert_eq!(names(&webp_dir), ["t.stealth.webp"]);
}

#[test]
fn resize_is_opt_in_and_reported() {
    let ws = workspace();
    let input = ws.root.join("big.png");
    write_image(&input, &noisy(320, 240, 11), ImageFormat::Png);
    let run = |extra: &[&str], out: &str| {
        let mut args: Vec<std::ffi::OsString> = vec![
            input.clone().into_os_string(),
            "--target-size".into(),
            "6KB".into(),
            "--json".into(),
            "--out-dir".into(),
            ws.root.join(out).into_os_string(),
        ];
        args.extend(extra.iter().map(|s| (*s).into()));
        stealth(args)
    };
    assert_eq!(
        code(&run(&[], "no_resize")),
        1,
        "refuses rather than silently shrinking"
    );
    let resized = run(&["--allow-resize", "--min-short-edge", "16"], "resize");
    assert_eq!(
        code(&resized),
        0,
        "{}",
        String::from_utf8_lossy(&resized.stderr)
    );
    let report = &json_lines(&resized)[0]["report"];
    assert_eq!(report["resized"], true);
    assert!(report["width"].as_u64().unwrap() < 320);
    assert!(report["output_bytes"].as_u64().unwrap() <= 6_000);
}

#[cfg(unix)]
#[test]
fn outputs_follow_the_umask_instead_of_being_private() {
    use std::os::unix::fs::PermissionsExt;
    let ws = workspace();
    let input = ws.root.join("a.png");
    write_image(&input, &noisy(32, 32, 12), ImageFormat::Png);
    let out_dir = ws.root.join("out");
    let result = stealth([
        input.as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
    ]);
    assert_eq!(code(&result), 0);
    // A plain File::create in the same directory shows what the umask allows (typically 0644).
    let reference = out_dir.join("reference");
    fs::File::create(&reference).unwrap();
    let expected = fs::metadata(&reference).unwrap().permissions().mode() & 0o777;
    let actual = fs::metadata(out_dir.join("a.stealth.jpg"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(
        actual, expected,
        "output mode {actual:o} should match a normal new file {expected:o}"
    );
}

// Linux only: macOS (APFS/HFS+) rejects non-UTF-8 file names outright (EILSEQ), so the fixture
// cannot even be created there, and Windows paths are UTF-16.
#[cfg(target_os = "linux")]
#[test]
fn non_utf8_paths_do_not_panic_or_abort_the_batch() {
    use std::os::unix::ffi::OsStrExt;
    let ws = workspace();
    let odd_dir = ws.root.join(OsStr::from_bytes(b"bad\xffdir"));
    fs::create_dir(&odd_dir).unwrap();
    write_image(
        &odd_dir.join("ok.png"),
        &noisy(48, 48, 13),
        ImageFormat::Png,
    );
    write_image(
        &odd_dir.join(OsStr::from_bytes(b"x\xfe.png")),
        &noisy(48, 48, 14),
        ImageFormat::Png,
    );
    let out_dir = ws.root.join("out");
    let result = stealth([
        odd_dir.as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        out_dir.as_os_str(),
        "--json".as_ref(),
    ]);
    assert_eq!(
        code(&result),
        0,
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(!String::from_utf8_lossy(&result.stderr).contains("panicked"));
    assert_eq!(json_lines(&result).len(), 2);
    assert_eq!(names(&out_dir).len(), 2);
}

#[cfg(unix)]
#[test]
fn symlinks_are_followed_when_named_but_skipped_when_scanning() {
    use std::os::unix::fs::symlink;
    let ws = workspace();
    let real = ws.root.join("real.png");
    write_image(&real, &noisy(48, 48, 15), ImageFormat::Png);
    let dir = ws.root.join("scan");
    fs::create_dir(&dir).unwrap();
    symlink(&real, dir.join("linked.png")).unwrap();
    symlink(&real, ws.root.join("direct.png")).unwrap();

    let named = stealth([
        ws.root.join("direct.png").as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        ws.root.join("out_named").as_os_str(),
    ]);
    assert_eq!(code(&named), 0);
    let scanned = stealth([
        dir.as_os_str(),
        "--target-size".as_ref(),
        "50KB".as_ref(),
        "--out-dir".as_ref(),
        ws.root.join("out_scan").as_os_str(),
    ]);
    assert_eq!(
        code(&scanned),
        2,
        "directory contained only a symlink, so there is nothing to do"
    );
}
