use clap::{Parser, Subcommand, ValueEnum};
use rustyrar_core::{
    ArchiveFormat, CancelToken, CompressionLevel, CompressionMethodChoice, ConvertOptions,
    CreateOptions, ExtractOptions, ExtractTarget, ProgressTracker, benchmark_compression,
    convert_archive, create_archive, detect_by_extension, diff_archives, extract_archive,
    get_archive_comment, hash_archive_entry, list_archive, preview_entry, set_archive_comment,
    test_archive,
};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "rustrar",
    version,
    about = "RustRAR — modern, memory-safe, multi-threaded archive utility"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Copy, Clone, ValueEnum)]
enum CliFormat {
    Zip,
    #[value(name = "7z")]
    SevenZ,
    Tar,
    #[value(name = "tar-gz", alias = "tgz")]
    TarGz,
    #[value(name = "tar-bz2", alias = "tbz2")]
    TarBz2,
    #[value(name = "tar-xz", alias = "txz")]
    TarXz,
    #[value(name = "tar-zst", alias = "tzst")]
    TarZst,
    Gz,
    Bz2,
    Xz,
    Zst,
}

impl From<CliFormat> for ArchiveFormat {
    fn from(value: CliFormat) -> Self {
        match value {
            CliFormat::Zip => ArchiveFormat::Zip,
            CliFormat::SevenZ => ArchiveFormat::SevenZ,
            CliFormat::Tar => ArchiveFormat::Tar,
            CliFormat::TarGz => ArchiveFormat::TarGz,
            CliFormat::TarBz2 => ArchiveFormat::TarBz2,
            CliFormat::TarXz => ArchiveFormat::TarXz,
            CliFormat::TarZst => ArchiveFormat::TarZst,
            CliFormat::Gz => ArchiveFormat::Gz,
            CliFormat::Bz2 => ArchiveFormat::Bz2,
            CliFormat::Xz => ArchiveFormat::Xz,
            CliFormat::Zst => ArchiveFormat::Zst,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum CliLevel {
    Store,
    Fast,
    Normal,
    Maximum,
    Ultra,
}

impl From<CliLevel> for CompressionLevel {
    fn from(value: CliLevel) -> Self {
        match value {
            CliLevel::Store => CompressionLevel::Store,
            CliLevel::Fast => CompressionLevel::Fast,
            CliLevel::Normal => CompressionLevel::Normal,
            CliLevel::Maximum => CompressionLevel::Maximum,
            CliLevel::Ultra => CompressionLevel::Ultra,
        }
    }
}

#[derive(Copy, Clone, ValueEnum)]
enum CliMethod {
    Auto,
    Store,
    Deflate,
    Bzip2,
    Lzma,
    Lzma2,
    Zstd,
}

impl From<CliMethod> for CompressionMethodChoice {
    fn from(value: CliMethod) -> Self {
        match value {
            CliMethod::Auto => CompressionMethodChoice::Auto,
            CliMethod::Store => CompressionMethodChoice::Store,
            CliMethod::Deflate => CompressionMethodChoice::Deflate,
            CliMethod::Bzip2 => CompressionMethodChoice::Bzip2,
            CliMethod::Lzma => CompressionMethodChoice::Lzma,
            CliMethod::Lzma2 => CompressionMethodChoice::Lzma2,
            CliMethod::Zstd => CompressionMethodChoice::Zstd,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// List archive entries without extracting
    List {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Create a new archive (.zip, .7z, .tar, .tar.gz, .tar.zst, .gz, .zst)
    Create {
        output: PathBuf,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(short, long, value_enum)]
        format: Option<CliFormat>,
        #[arg(short, long, value_enum, default_value_t = CliLevel::Normal)]
        level: CliLevel,
        #[arg(short, long, value_enum, default_value_t = CliMethod::Auto)]
        method: CliMethod,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(short = 'j', long, default_value_t = 0)]
        threads: usize,
        /// Split output archive into .001, .002 volumes of N megabytes
        #[arg(long)]
        split_mb: Option<u64>,
        /// Enable solid compression block for 7Z archives (highest compression ratio)
        #[arg(long)]
        solid: bool,
    },
    /// Convert any archive (.rar, .zip, .7z, .001, ...) into another format/method
    Convert {
        source: PathBuf,
        output: PathBuf,
        #[arg(short, long, value_enum)]
        format: Option<CliFormat>,
        #[arg(short, long, value_enum, default_value_t = CliLevel::Maximum)]
        level: CliLevel,
        #[arg(short, long, value_enum, default_value_t = CliMethod::Auto)]
        method: CliMethod,
        #[arg(long)]
        source_password: Option<String>,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(short = 'j', long, default_value_t = 0)]
        threads: usize,
        #[arg(long)]
        split_mb: Option<u64>,
        /// Enable solid compression block for 7Z archives
        #[arg(long)]
        solid: bool,
    },
    /// Extract an archive (.zip, .rar, .7z, .tar, .tar.gz, .gz, .zst, .001)
    Extract {
        archive: PathBuf,
        /// Extract directly beside the archive
        #[arg(long, conflicts_with_all = ["to_folder", "smart", "output"])]
        here: bool,
        /// Extract into a subfolder named after the archive
        #[arg(long, conflicts_with_all = ["here", "smart", "output"])]
        to_folder: bool,
        /// Smart extract: avoid double folder when archive has a single root folder
        #[arg(long, conflicts_with_all = ["here", "to_folder", "output"])]
        smart: bool,
        /// Extract into a custom directory
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Optional specific archive entries to extract
        #[arg(long = "entry")]
        entries: Vec<String>,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        overwrite: bool,
        #[arg(short = 'j', long, default_value_t = 0)]
        threads: usize,
    },
    /// Compute CRC32, MD5, SHA-256, and BLAKE3 hashes for an archive entry
    Hash {
        archive: PathBuf,
        entry: String,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Verify archive integrity and checksums
    Test {
        archive: PathBuf,
        #[arg(short, long)]
        password: Option<String>,
    },
    /// Preview a text, code, or image entry inside an archive
    Preview {
        archive: PathBuf,
        entry: String,
        #[arg(short, long)]
        password: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Compare two archives and report added, removed, and modified entries
    Diff {
        left: PathBuf,
        right: PathBuf,
        #[arg(long)]
        left_password: Option<String>,
        #[arg(long)]
        right_password: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// View or set an embedded archive comment (ZIP read/write, RAR read-only)
    Comment {
        archive: PathBuf,
        #[arg(long)]
        set: Option<String>,
    },
    /// Benchmark compression speed and size across algorithms on input files/folders
    Benchmark {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        #[arg(short, long, value_enum, default_value_t = CliLevel::Normal)]
        level: CliLevel,
        #[arg(short = 'j', long, default_value_t = 0)]
        threads: usize,
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let cancel = CancelToken::new();

    match run(cli, &cancel) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("\nrustyrar error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli, cancel: &CancelToken) -> Result<(), Box<dyn std::error::Error>> {
    match cli.command {
        Commands::List {
            archive,
            password,
            json,
        } => {
            let listing = list_archive(&archive, password.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&listing)?);
            } else {
                println!(
                    "{} ({}) — {} files, {} folders, {} uncompressed",
                    listing.archive_path.display(),
                    listing.format_label,
                    listing.entry_count,
                    listing.folder_count,
                    human_bytes(listing.total_uncompressed)
                );
                println!("{:<12} {:<12} {:<8} {:<5} {}", "Size", "Packed", "Ratio", "Enc", "Path");
                for e in listing.entries {
                    let size = if e.is_dir {
                        "<DIR>".to_owned()
                    } else {
                        human_bytes(e.size)
                    };
                    let packed = e
                        .compressed_size
                        .map(human_bytes)
                        .unwrap_or_else(|| "-".to_owned());
                    let ratio = e
                        .ratio
                        .map(|r| format!("{r:.1}%"))
                        .unwrap_or_else(|| "-".to_owned());
                    let enc = if e.encrypted { "AES" } else { "-" };
                    println!("{size:<12} {packed:<12} {ratio:<8} {enc:<5} {}", e.path);
                }
            }
        }
        Commands::Create {
            output,
            inputs,
            format,
            level,
            method,
            password,
            threads,
            split_mb,
            solid,
        } => {
            let resolved_fmt = match format {
                Some(f) => f.into(),
                None => detect_by_extension(&output)?,
            };
            let tracker = make_cli_tracker("create");
            let opts = CreateOptions {
                inputs,
                output_path: output,
                format: resolved_fmt,
                level: level.into(),
                method: method.into(),
                password,
                threads,
                split_size_bytes: split_mb.map(|m| m.saturating_mul(1024 * 1024)),
                solid,
            };
            let summary = create_archive(&opts, &tracker, cancel)?;
            eprintln!();
            println!(
                "Created {} ({}) — {} files ({}) in {} ms ({:.2} MB/s)",
                summary.output_path.display(),
                summary.format.label(),
                summary.files_processed,
                human_bytes(summary.bytes_processed),
                summary.elapsed_ms,
                summary.average_speed_mb_s
            );
        }
        Commands::Convert {
            source,
            output,
            format,
            level,
            method,
            source_password,
            password,
            threads,
            split_mb,
            solid,
        } => {
            let resolved_fmt = match format {
                Some(f) => f.into(),
                None => detect_by_extension(&output)?,
            };
            let tracker = make_cli_tracker("convert");
            let opts = ConvertOptions {
                source_path: source,
                output_path: output,
                target_format: resolved_fmt,
                level: level.into(),
                method: method.into(),
                source_password,
                target_password: password,
                threads,
                split_size_bytes: split_mb.map(|m| m.saturating_mul(1024 * 1024)),
                solid,
            };
            let summary = convert_archive(&opts, &tracker, cancel)?;
            eprintln!();
            println!(
                "Converted to {} ({}) — {} files ({}) in {} ms ({:.2} MB/s)",
                summary.output_path.display(),
                summary.format.label(),
                summary.files_processed,
                human_bytes(summary.bytes_processed),
                summary.elapsed_ms,
                summary.average_speed_mb_s
            );
        }
        Commands::Extract {
            archive,
            here,
            to_folder,
            smart,
            output,
            entries,
            password,
            overwrite,
            threads,
        } => {
            let target = if let Some(dir) = output {
                ExtractTarget::Custom(dir)
            } else if here {
                ExtractTarget::Here
            } else if smart {
                ExtractTarget::Smart
            } else if to_folder {
                ExtractTarget::ToFolder
            } else {
                ExtractTarget::Smart
            };
            let tracker = make_cli_tracker("extract");
            let opts = ExtractOptions {
                archive_path: archive,
                target,
                password,
                selected_entries: entries,
                overwrite,
            };
            let summary = extract_archive(&opts, threads, &tracker, cancel)?;
            eprintln!();
            println!(
                "Extracted to {} ({}) — {} files ({}) in {} ms ({:.2} MB/s)",
                summary.output_path.display(),
                summary.format.label(),
                summary.files_processed,
                human_bytes(summary.bytes_processed),
                summary.elapsed_ms,
                summary.average_speed_mb_s
            );
        }
        Commands::Hash {
            archive,
            entry,
            password,
            json,
        } => {
            let hashes = hash_archive_entry(&archive, &entry, password.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&hashes)?);
            } else {
                println!("Entry:  {} ({})", hashes.entry_path, human_bytes(hashes.size));
                println!("CRC32:  {}", hashes.crc32.to_uppercase());
                println!("MD5:    {}", hashes.md5);
                println!("SHA256: {}", hashes.sha256);
                println!("BLAKE3: {}", hashes.blake3);
            }
        }
        Commands::Test { archive, password } => {
            let tracker = make_cli_tracker("test");
            let summary = test_archive(&archive, password.as_deref(), &tracker, cancel)?;
            eprintln!();
            println!(
                "Verified {} ({}) — {} files ({}) OK in {} ms",
                summary.archive_path.display(),
                summary.format.label(),
                summary.files_tested,
                human_bytes(summary.bytes_verified),
                summary.elapsed_ms
            );
        }
        Commands::Preview {
            archive,
            entry,
            password,
            json,
        } => {
            let content = preview_entry(&archive, &entry, password.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&content)?);
            } else {
                match content {
                    rustyrar_core::PreviewContent::Text { text, language, .. } => {
                        println!("--- [{language}] {entry} ---\n{text}");
                    }
                    rustyrar_core::PreviewContent::Image { mime, size, .. } => {
                        println!("Image ({mime}, {})", human_bytes(size));
                    }
                    rustyrar_core::PreviewContent::Pdf { size, .. } => {
                        println!("PDF Document ({})", human_bytes(size));
                    }
                    rustyrar_core::PreviewContent::Binary {
                        size,
                        hex_head,
                        message,
                    } => {
                        println!("{message} ({})\n{hex_head}", human_bytes(size));
                    }
                }
            }
        }
        Commands::Diff {
            left,
            right,
            left_password,
            right_password,
            json,
        } => {
            let report = diff_archives(
                &left,
                &right,
                left_password.as_deref(),
                right_password.as_deref(),
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Diff: {} vs {} (+{} -{} ~{} ={})",
                    left.display(),
                    right.display(),
                    report.added_count,
                    report.removed_count,
                    report.modified_count,
                    report.unchanged_count
                );
                for e in report.entries {
                    let tag = match e.status {
                        rustyrar_core::DiffStatus::Added => "+",
                        rustyrar_core::DiffStatus::Removed => "-",
                        rustyrar_core::DiffStatus::Modified => "~",
                        rustyrar_core::DiffStatus::Unchanged => "=",
                    };
                    println!("[{tag}] {:+} B\t{}", e.size_delta, e.path);
                }
            }
        }
        Commands::Comment { archive, set } => {
            let info = if let Some(text) = set {
                set_archive_comment(&archive, &text)?
            } else {
                get_archive_comment(&archive, None)?
            };
            match info.comment {
                Some(c) => println!("{c}"),
                None => println!("(no comment)"),
            }
        }
        Commands::Benchmark {
            inputs,
            level,
            threads,
            json,
        } => {
            let report = benchmark_compression(&inputs, level.into(), threads, cancel)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!(
                    "Benchmark ({} files, {})",
                    report.file_count,
                    human_bytes(report.original_bytes)
                );
                for r in report.results {
                    if let Some(err) = r.error {
                        println!("{:<18} ERROR: {err}", r.label);
                    } else {
                        println!(
                            "{:<18} {:<10} {:>6.1}%  {:>6} ms  {:>7.1} MB/s{}{}",
                            r.label,
                            human_bytes(r.compressed_bytes),
                            r.ratio_percent,
                            r.elapsed_ms,
                            r.speed_mb_s,
                            if r.is_fastest { " [FASTEST]" } else { "" },
                            if r.is_smallest { " [SMALLEST]" } else { "" }
                        );
                    }
                }
            }
        }
    };
    Ok(())
}

fn make_cli_tracker(op: &str) -> ProgressTracker {
    ProgressTracker::new(op, 0, 0, |ev| {
        eprint!(
            "\r[{:.1}%] {}/{} files · {:.2} MB/s · {}",
            ev.percent, ev.files_done, ev.files_total, ev.speed_mb_s, ev.current_file
        );
        let _ = io::stderr().flush();
    })
}

fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}
