#![forbid(unsafe_code)]

use clap::{Parser, ValueEnum};
use rayon::prelude::*;
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};
use stealth_core::{compress, Format, Options, MAX_INPUT_BYTES};

#[derive(Clone, Copy, ValueEnum)]
enum OutputFormat {
    Jpeg,
    Png,
    Webp,
}

impl From<OutputFormat> for Format {
    fn from(value: OutputFormat) -> Self {
        match value {
            OutputFormat::Jpeg => Self::Jpeg,
            OutputFormat::Png => Self::Png,
            OutputFormat::Webp => Self::Webp,
        }
    }
}

#[derive(Parser)]
#[command(version, about = "Compress static images to a strict byte budget")]
struct Args {
    /// Input files or non-recursive directories.
    #[arg(required = true, num_args = 1..)]
    inputs: Vec<PathBuf>,
    /// Integer bytes, KB/MB (decimal) or KiB/MiB (binary).
    #[arg(long, value_parser = parse_size)]
    target_size: usize,
    #[arg(long, value_enum, default_value = "jpeg")]
    format: OutputFormat,
    #[arg(long, default_value = "40", value_parser = clap::value_parser!(u8).range(1..=100))]
    min_quality: u8,
    #[arg(long, default_value = "95", value_parser = clap::value_parser!(u8).range(1..=100))]
    max_quality: u8,
    #[arg(long)]
    allow_resize: bool,
    #[arg(long, default_value_t = 128)]
    min_short_edge: u32,
    /// Explicitly flatten transparent pixels on white for JPEG.
    #[arg(long)]
    flatten_alpha: bool,
    /// Explicitly quantize PNG output to an indexed palette with at most this many colors.
    #[arg(long, value_parser = clap::value_parser!(u16).range(2..=256))]
    palette_colors: Option<u16>,
    /// Explicitly opt in to quality-controlled lossy WebP encoding.
    #[arg(long)]
    lossy_webp: bool,
    #[arg(long, default_value = "compressed")]
    out_dir: PathBuf,
    #[arg(long, default_value = "1", value_parser = clap::value_parser!(u8).range(1..=4))]
    jobs: u8,
    /// Emit one JSON object per input on stdout.
    #[arg(long)]
    json: bool,
}

fn parse_size(raw: &str) -> Result<usize, String> {
    let text = raw.trim().to_ascii_uppercase();
    let split = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let n = text[..split]
        .parse::<usize>()
        .map_err(|_| "expected integer size".to_string())?;
    let factor = match text[split..].trim() {
        "" | "B" => 1,
        "KB" => 1_000,
        "MB" => 1_000_000,
        "KIB" => 1024,
        "MIB" => 1024 * 1024,
        _ => return Err("supported units: B, KB, MB, KiB, MiB".into()),
    };
    n.checked_mul(factor)
        .filter(|n| *n > 0)
        .ok_or_else(|| "size is zero or too large".into())
}

fn supported_extension(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "jpg" | "jpeg" | "png" | "webp"
        )
    })
}

/// Lossy display form for reports; reports must never panic on odd path bytes.
fn show(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Temporary file in the output directory. `NamedTempFile` defaults to mode 0600 on Unix,
/// which would leave every result unreadable to other users regardless of umask.
#[cfg(unix)]
fn new_temp(parent: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;
    let mut builder = tempfile::Builder::new();
    // Subject to the process umask, exactly like any other newly created file.
    builder.permissions(fs::Permissions::from_mode(0o666));
    builder.tempfile_in(parent)
}

/// Non-Unix platforms have no mode bits to widen; the default is already correct there.
#[cfg(not(unix))]
fn new_temp(parent: &Path) -> std::io::Result<tempfile::NamedTempFile> {
    tempfile::Builder::new().tempfile_in(parent)
}

/// Explicit arguments follow symlinks; directory scans below do not (see `collect_inputs`).
fn collect_inputs(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for input in inputs {
        let metadata = fs::metadata(input).map_err(|e| format!("{}: {e}", input.display()))?;
        if metadata.is_dir() {
            for entry in fs::read_dir(input).map_err(|e| e.to_string())? {
                let entry = entry.map_err(|e| e.to_string())?;
                if entry.file_type().map_err(|e| e.to_string())?.is_file()
                    && supported_extension(&entry.path())
                {
                    files.push(entry.path());
                }
            }
        } else if metadata.is_file() {
            files.push(input.clone());
        } else {
            return Err(format!(
                "not a regular file or directory: {}",
                input.display()
            ));
        }
    }
    files.sort();
    if files.is_empty() {
        return Err("no input images found".into());
    }
    Ok(files)
}

#[cfg(windows)]
fn windows_reserved_output_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    let base = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end_matches(' ');
    let alias = base.to_ascii_uppercase();
    matches!(
        alias.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || alias
        .strip_prefix("COM")
        .or_else(|| alias.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn run_one(input: &Path, output: &Path, options: Options) -> Result<Value, String> {
    #[cfg(windows)]
    let output_name = output.file_name().ok_or("output has no file name")?;
    #[cfg(windows)]
    if windows_reserved_output_name(output_name) {
        return Err(format!(
            "reserved Windows output name: {}",
            output.display()
        ));
    }
    let exists = || format!("output already exists: {}", output.display());
    // Cheap early exit; `persist_noclobber` below is still the authority under races.
    if output.symlink_metadata().is_ok() {
        return Err(exists());
    }
    let file = File::open(input).map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    file.take((MAX_INPUT_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let result = compress(&bytes, options).map_err(|e| e.to_string())?;
    let parent = output.parent().ok_or("output has no parent")?;
    #[cfg(windows)]
    let parent_path = {
        let parent = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        // tempfile uses MoveFileExW directly. Both paths must use the extended
        // Windows namespace when the destination exceeds legacy MAX_PATH.
        parent
            .canonicalize()
            .map_err(|e| format!("resolve output directory: {e}"))?
    };
    #[cfg(windows)]
    let (publish_dir, publish_path) = (parent_path.as_path(), parent_path.join(output_name));
    #[cfg(not(windows))]
    let (publish_dir, publish_path) = (parent, output);
    let mut temp = new_temp(publish_dir).map_err(|e| e.to_string())?;
    temp.write_all(&result.bytes).map_err(|e| e.to_string())?;
    temp.as_file().sync_all().map_err(|e| e.to_string())?;
    temp.persist_noclobber(publish_path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            exists()
        } else {
            e.to_string()
        }
    })?;
    Ok(json!({
        "status": "ok",
        "input": show(input),
        "output": show(output),
        "report": result.report,
    }))
}

fn run(args: Args) -> Result<bool, String> {
    if args.min_quality > args.max_quality {
        return Err("min-quality must not exceed max-quality".into());
    }
    let mut options = Options::new(args.target_size, args.format.into());
    options.min_quality = args.min_quality;
    options.max_quality = args.max_quality;
    options.allow_resize = args.allow_resize;
    options.min_short_edge = args.min_short_edge;
    options.flatten_alpha = args.flatten_alpha;
    options.palette_colors = args.palette_colors;
    options.lossy_webp = args.lossy_webp;
    options.validate().map_err(|e| e.to_string())?;
    let inputs = collect_inputs(&args.inputs)?;
    let mut used = HashSet::new();
    let mut tasks = Vec::new();
    for input in inputs {
        // Lossy so one oddly named file cannot abort the batch; collisions are still caught.
        let stem = input
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .ok_or("input has no file name")?;
        let name = format!("{stem}.stealth.{}", options.format.extension());
        if !used.insert(name.to_lowercase()) {
            return Err(format!("output name collision: {name}"));
        }
        let output = args.out_dir.join(name);
        tasks.push((input, output));
    }
    fs::create_dir_all(&args.out_dir).map_err(|e| e.to_string())?;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(usize::from(args.jobs))
        .build()
        .map_err(|e| e.to_string())?;
    let results: Vec<_> = pool.install(|| {
        tasks
            .par_iter()
            .map(|(input, output)| match run_one(input, output, options) {
                Ok(value) => (true, value),
                Err(error) => (
                    false,
                    json!({
                        "status": "error",
                        "input": show(input),
                        "output": show(output),
                        "error": error,
                    }),
                ),
            })
            .collect()
    });
    let mut success = true;
    for (ok, value) in results {
        success &= ok;
        if args.json {
            println!("{value}");
        } else if ok {
            println!(
                "{} -> {} ({} bytes, {} attempts)",
                value["input"].as_str().unwrap_or_default(),
                value["output"].as_str().unwrap_or_default(),
                value["report"]["output_bytes"],
                value["report"]["attempts"]
            );
        } else {
            eprintln!(
                "{}: {}",
                value["input"].as_str().unwrap_or_default(),
                value["error"].as_str().unwrap_or_default()
            );
        }
    }
    Ok(success)
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            eprintln!("stealth: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_size;

    #[cfg(windows)]
    #[test]
    fn windows_output_names_exclude_device_aliases() {
        use super::windows_reserved_output_name;
        use std::ffi::OsStr;

        for name in ["NUL.stealth.png", "coM2 .stealth.jpg", "LPT¹.stealth.webp"] {
            assert!(windows_reserved_output_name(OsStr::new(name)), "{name}");
        }
        for name in [
            "photo.stealth.png",
            "com12.stealth.jpg",
            "auxiliary.stealth.webp",
        ] {
            assert!(!windows_reserved_output_name(OsStr::new(name)), "{name}");
        }
    }

    #[test]
    fn sizes_have_explicit_units() {
        assert_eq!(parse_size("200KB"), Ok(200_000));
        assert_eq!(parse_size("200KiB"), Ok(204_800));
        assert_eq!(parse_size("1"), Ok(1));
        assert!(parse_size("0").is_err());
        assert!(parse_size("1.5MB").is_err());
        assert!(parse_size("999999999999999999999999999999MB").is_err());
    }
}
