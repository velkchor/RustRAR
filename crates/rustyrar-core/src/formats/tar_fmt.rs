use bzip2::read::BzDecoder;
use bzip2::write::BzEncoder;
use bzip2::Compression as BzCompression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use lzma_rust2::{XzOptions, XzReader, XzWriter};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use tar::{Archive, Builder, EntryType};

use crate::formats::{
    build_listing, collect_input_items, format_unix_timestamp, make_entry, matches_selection,
};
use crate::model::{
    ArchiveEntry, ArchiveFormat, ArchiveListing, CompressionLevel, OperationSummary, PreviewContent,
    TestSummary,
};
use crate::preview::{build_preview, max_preview_bytes_for_entry};
use crate::progress::{CancelToken, ProgressTracker, TrackedReader, TrackedWriter};
use crate::security::{normalize_archive_entry_path, sanitize_extract_path};
use crate::RustyRarError;

pub fn list_tar(path: &Path, format: ArchiveFormat) -> Result<ArchiveListing, RustyRarError> {
    let entries = match format {
        ArchiveFormat::Tar => read_tar_entries(BufReader::new(File::open(path)?))?,
        ArchiveFormat::TarGz => read_tar_entries(GzDecoder::new(BufReader::new(File::open(path)?)))?,
        ArchiveFormat::TarBz2 => {
            read_tar_entries(BzDecoder::new(BufReader::new(File::open(path)?)))?
        }
        ArchiveFormat::TarXz => {
            read_tar_entries(XzReader::new(BufReader::new(File::open(path)?), true))?
        }
        ArchiveFormat::TarZst => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(path)?))?;
            read_tar_entries(dec)?
        }
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz => {
            let archive_size = fs::metadata(path)?.len();
            let (inner_name, method) = match format {
                ArchiveFormat::Gz => (strip_single_ext(path, ".gz"), "GZip"),
                ArchiveFormat::Bz2 => (strip_single_ext(path, ".bz2"), "Bzip2"),
                ArchiveFormat::Xz => (strip_single_ext(path, ".xz"), "XZ"),
                _ => unreachable!(),
            };
            let e = make_entry(
                &inner_name,
                false,
                archive_size,
                Some(archive_size),
                None,
                false,
                Some(method.to_owned()),
                None,
            )?;
            vec![e]
        }
        _ => return Err(RustyRarError::UnsupportedFormat(path.display().to_string())),
    };

    build_listing(path, format, entries)
}

fn read_tar_entries<R: Read>(reader: R) -> Result<Vec<ArchiveEntry>, RustyRarError> {
    let mut archive = Archive::new(reader);
    let mut out = Vec::new();

    for entry_res in archive.entries()? {
        let entry = entry_res?;
        let raw_path = entry.path()?.to_string_lossy().into_owned();
        if raw_path.is_empty() || raw_path == "." || raw_path == "./" {
            continue;
        }
        let header = entry.header();
        let kind = header.entry_type();
        let is_dir = kind.is_dir();
        let size = header.size().unwrap_or(0);
        let modified = header.mtime().ok().and_then(format_unix_timestamp);

        let norm = normalize_archive_entry_path(&raw_path)?;
        if norm.is_empty() {
            continue;
        }
        out.push(make_entry(
            &norm,
            is_dir,
            size,
            None,
            modified,
            false,
            Some("TAR".to_owned()),
            None,
        )?);
    }

    Ok(out)
}

pub fn create_tar_or_gz(
    inputs: &[std::path::PathBuf],
    output_path: &Path,
    format: ArchiveFormat,
    level: CompressionLevel,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    cancel.check()?;
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }

    match format {
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz => {
            if inputs.len() != 1 || !inputs[0].is_file() {
                return Err(RustyRarError::InvalidInput(format!(
                    "single-stream .{} requires exactly one input file (use .tar.{} for folders or multiple files)",
                    format.extension(),
                    format.extension()
                )));
            }
            let src = &inputs[0];
            let total = fs::metadata(src)?.len();
            tracker.set_totals(1, total);
            tracker.set_current_file(src.file_name().unwrap_or_default().to_string_lossy());

            let out_file = BufWriter::new(File::create(output_path)?);
            let mut reader = TrackedReader::new(BufReader::new(File::open(src)?), tracker, cancel);
            match format {
                ArchiveFormat::Gz => {
                    let mut encoder = GzEncoder::new(out_file, Compression::new(level.gzip_level()));
                    io::copy(&mut reader, &mut encoder)?;
                    encoder.finish()?;
                }
                ArchiveFormat::Bz2 => {
                    let mut encoder =
                        BzEncoder::new(out_file, BzCompression::new(level.bzip2_level()));
                    io::copy(&mut reader, &mut encoder)?;
                    encoder.finish()?;
                }
                ArchiveFormat::Xz => {
                    let mut encoder =
                        XzWriter::new(out_file, XzOptions::with_preset(level.xz_preset()))?;
                    io::copy(&mut reader, &mut encoder)?;
                    encoder.finish()?;
                }
                _ => unreachable!(),
            }
            tracker.inc_files(1);
            tracker.finish();

            let snap = tracker.snapshot();
            Ok(OperationSummary {
                output_path: output_path.to_path_buf(),
                format,
                files_processed: 1,
                bytes_processed: total,
                elapsed_ms: snap.elapsed_ms,
                average_speed_mb_s: snap.speed_mb_s,
                split_parts: None,
            })
        }
        ArchiveFormat::Tar | ArchiveFormat::TarGz | ArchiveFormat::TarBz2 | ArchiveFormat::TarXz => {
            let (items, total_bytes) = collect_input_items(inputs)?;
            let file_count = items.iter().filter(|i| !i.is_dir).count() as u64;
            tracker.set_totals(file_count, total_bytes);

            let out_file = BufWriter::new(File::create(output_path)?);
            match format {
                ArchiveFormat::Tar => {
                    let mut builder = Builder::new(out_file);
                    write_tar_items(&mut builder, &items, tracker, cancel)?;
                    builder.finish()?;
                }
                ArchiveFormat::TarGz => {
                    let encoder = GzEncoder::new(out_file, Compression::new(level.gzip_level()));
                    let mut builder = Builder::new(encoder);
                    write_tar_items(&mut builder, &items, tracker, cancel)?;
                    let encoder = builder.into_inner()?;
                    encoder.finish()?;
                }
                ArchiveFormat::TarBz2 => {
                    let encoder =
                        BzEncoder::new(out_file, BzCompression::new(level.bzip2_level()));
                    let mut builder = Builder::new(encoder);
                    write_tar_items(&mut builder, &items, tracker, cancel)?;
                    let encoder = builder.into_inner()?;
                    encoder.finish()?;
                }
                ArchiveFormat::TarXz => {
                    let encoder =
                        XzWriter::new(out_file, XzOptions::with_preset(level.xz_preset()))?;
                    let mut builder = Builder::new(encoder);
                    write_tar_items(&mut builder, &items, tracker, cancel)?;
                    let encoder = builder.into_inner()?;
                    encoder.finish()?;
                }
                _ => unreachable!(),
            }

            tracker.finish();
            let snap = tracker.snapshot();
            Ok(OperationSummary {
                output_path: output_path.to_path_buf(),
                format,
                files_processed: snap.files_done,
                bytes_processed: snap.bytes_done,
                elapsed_ms: snap.elapsed_ms,
                average_speed_mb_s: snap.speed_mb_s,
                split_parts: None,
            })
        }
        _ => Err(RustyRarError::UnsupportedFormat(output_path.display().to_string())),
    }
}

pub fn write_tar_items<W: Write>(
    builder: &mut Builder<W>,
    items: &[crate::formats::InputItem],
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<(), RustyRarError> {
    for item in items {
        cancel.check()?;
        tracker.set_current_file(&item.archive_path);
        if item.is_dir {
            builder.append_dir(&item.archive_path, &item.disk_path)?;
        } else {
            let mut file = TrackedReader::new(File::open(&item.disk_path)?, tracker, cancel);
            let meta = fs::metadata(&item.disk_path)?;
            let mut header = tar::Header::new_gnu();
            header.set_metadata(&meta);
            header.set_size(meta.len());
            header.set_cksum();
            builder.append_data(&mut header, &item.archive_path, &mut file)?;
            tracker.inc_files(1);
        }
    }
    Ok(())
}

pub fn extract_tar(
    archive_path: &Path,
    dest_dir: &Path,
    format: ArchiveFormat,
    selected: &[String],
    overwrite: bool,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    cancel.check()?;
    fs::create_dir_all(dest_dir)?;

    match format {
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz => {
            let out_name = match format {
                ArchiveFormat::Gz => strip_single_ext(archive_path, ".gz"),
                ArchiveFormat::Bz2 => strip_single_ext(archive_path, ".bz2"),
                ArchiveFormat::Xz => strip_single_ext(archive_path, ".xz"),
                _ => unreachable!(),
            };
            let target = sanitize_extract_path(dest_dir, &out_name)?;
            if target.exists() && !overwrite {
                return Err(RustyRarError::AlreadyExists(target.display().to_string()));
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            tracker.set_totals(1, fs::metadata(archive_path)?.len());
            tracker.set_current_file(&out_name);
            let mut out =
                TrackedWriter::new(BufWriter::new(File::create(&target)?), tracker, cancel);
            match format {
                ArchiveFormat::Gz => {
                    let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
                    io::copy(&mut dec, &mut out)?;
                }
                ArchiveFormat::Bz2 => {
                    let mut dec = BzDecoder::new(BufReader::new(File::open(archive_path)?));
                    io::copy(&mut dec, &mut out)?;
                }
                ArchiveFormat::Xz => {
                    let mut dec = XzReader::new(BufReader::new(File::open(archive_path)?), true);
                    io::copy(&mut dec, &mut out)?;
                }
                _ => unreachable!(),
            }
            out.flush()?;
            tracker.inc_files(1);
            tracker.finish();
            let snap = tracker.snapshot();
            Ok(OperationSummary {
                output_path: dest_dir.to_path_buf(),
                format,
                files_processed: 1,
                bytes_processed: snap.bytes_done,
                elapsed_ms: snap.elapsed_ms,
                average_speed_mb_s: snap.speed_mb_s,
                split_parts: None,
            })
        }
        ArchiveFormat::Tar => extract_tar_stream(
            BufReader::new(File::open(archive_path)?),
            dest_dir,
            format,
            selected,
            overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarGz => extract_tar_stream(
            GzDecoder::new(BufReader::new(File::open(archive_path)?)),
            dest_dir,
            format,
            selected,
            overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarBz2 => extract_tar_stream(
            BzDecoder::new(BufReader::new(File::open(archive_path)?)),
            dest_dir,
            format,
            selected,
            overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarXz => extract_tar_stream(
            XzReader::new(BufReader::new(File::open(archive_path)?), true),
            dest_dir,
            format,
            selected,
            overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarZst => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            extract_tar_stream(dec, dest_dir, format, selected, overwrite, tracker, cancel)
        }
        _ => Err(RustyRarError::UnsupportedFormat(
            archive_path.display().to_string(),
        )),
    }
}

fn extract_tar_stream<R: Read>(
    reader: R,
    dest_dir: &Path,
    format: ArchiveFormat,
    selected: &[String],
    overwrite: bool,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    let mut archive = Archive::new(reader);
    for entry_res in archive.entries()? {
        cancel.check()?;
        let mut entry = entry_res?;
        let raw_path = entry.path()?.to_string_lossy().into_owned();
        if raw_path.is_empty() || raw_path == "." || raw_path == "./" {
            continue;
        }
        let kind = entry.header().entry_type();

        // Reject symlinks and hardlinks in untrusted archives to prevent Zip-Slip / link attacks.
        if kind == EntryType::Symlink || kind == EntryType::Link {
            if let Ok(Some(link_target)) = entry.link_name() {
                let link_str = link_target.to_string_lossy();
                if sanitize_extract_path(dest_dir, &link_str).is_err() {
                    return Err(RustyRarError::UnsafePath {
                        entry: raw_path,
                        reason: format!("symlink/hardlink target '{link_str}' escapes destination"),
                    });
                }
            }
            continue;
        }

        let norm = normalize_archive_entry_path(&raw_path)?;
        if norm.is_empty() || !matches_selection(&norm, selected) {
            continue;
        }

        let target = sanitize_extract_path(dest_dir, &raw_path)?;
        tracker.set_current_file(&norm);

        if kind.is_dir() {
            fs::create_dir_all(&target)?;
            continue;
        }

        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        if target.exists() && !overwrite {
            return Err(RustyRarError::AlreadyExists(target.display().to_string()));
        }

        let mut writer = TrackedWriter::new(BufWriter::new(File::create(&target)?), tracker, cancel);
        io::copy(&mut entry, &mut writer)?;
        writer.flush()?;
        tracker.inc_files(1);
    }

    tracker.finish();
    let snap = tracker.snapshot();
    Ok(OperationSummary {
        output_path: dest_dir.to_path_buf(),
        format,
        files_processed: snap.files_done,
        bytes_processed: snap.bytes_done,
        elapsed_ms: snap.elapsed_ms,
        average_speed_mb_s: snap.speed_mb_s,
        split_parts: None,
    })
}

pub fn test_tar(
    archive_path: &Path,
    format: ArchiveFormat,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<TestSummary, RustyRarError> {
    cancel.check()?;
    match format {
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz => {
            let mut sink = TrackedWriter::new(io::sink(), tracker, cancel);
            let bytes = match format {
                ArchiveFormat::Gz => {
                    let mut dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
                    io::copy(&mut dec, &mut sink)?
                }
                ArchiveFormat::Bz2 => {
                    let mut dec = BzDecoder::new(BufReader::new(File::open(archive_path)?));
                    io::copy(&mut dec, &mut sink)?
                }
                ArchiveFormat::Xz => {
                    let mut dec = XzReader::new(BufReader::new(File::open(archive_path)?), true);
                    io::copy(&mut dec, &mut sink)?
                }
                _ => unreachable!(),
            };
            tracker.inc_files(1);
            tracker.finish();
            Ok(TestSummary {
                archive_path: archive_path.to_path_buf(),
                format,
                files_tested: 1,
                bytes_verified: bytes,
                elapsed_ms: tracker.elapsed().as_millis() as u64,
                ok: true,
            })
        }
        ArchiveFormat::Tar => test_tar_stream(
            BufReader::new(File::open(archive_path)?),
            archive_path,
            format,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarGz => test_tar_stream(
            GzDecoder::new(BufReader::new(File::open(archive_path)?)),
            archive_path,
            format,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarBz2 => test_tar_stream(
            BzDecoder::new(BufReader::new(File::open(archive_path)?)),
            archive_path,
            format,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarXz => test_tar_stream(
            XzReader::new(BufReader::new(File::open(archive_path)?), true),
            archive_path,
            format,
            tracker,
            cancel,
        ),
        ArchiveFormat::TarZst => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            test_tar_stream(dec, archive_path, format, tracker, cancel)
        }
        _ => Err(RustyRarError::UnsupportedFormat(
            archive_path.display().to_string(),
        )),
    }
}

fn test_tar_stream<R: Read>(
    reader: R,
    archive_path: &Path,
    format: ArchiveFormat,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<TestSummary, RustyRarError> {
    let mut archive = Archive::new(reader);
    let mut files = 0u64;
    let mut bytes = 0u64;
    for entry_res in archive.entries()? {
        cancel.check()?;
        let mut entry = entry_res?;
        let raw_path = entry.path()?.to_string_lossy().into_owned();
        if raw_path.is_empty() || raw_path == "." || raw_path == "./" {
            continue;
        }
        let _ = normalize_archive_entry_path(&raw_path)?;
        tracker.set_current_file(&raw_path);
        if !entry.header().entry_type().is_dir() {
            let mut sink = TrackedWriter::new(io::sink(), tracker, cancel);
            bytes = bytes.saturating_add(io::copy(&mut entry, &mut sink)?);
            files += 1;
            tracker.inc_files(1);
        }
    }
    tracker.finish();
    Ok(TestSummary {
        archive_path: archive_path.to_path_buf(),
        format,
        files_tested: files,
        bytes_verified: bytes,
        elapsed_ms: tracker.elapsed().as_millis() as u64,
        ok: true,
    })
}

pub fn preview_tar_or_gz(
    archive_path: &Path,
    format: ArchiveFormat,
    entry_path: &str,
) -> Result<PreviewContent, RustyRarError> {
    let max_bytes = max_preview_bytes_for_entry(entry_path);
    match format {
        ArchiveFormat::Gz | ArchiveFormat::Bz2 | ArchiveFormat::Xz => {
            let mut buf = Vec::new();
            match format {
                ArchiveFormat::Gz => {
                    let dec = GzDecoder::new(BufReader::new(File::open(archive_path)?));
                    dec.take((max_bytes + 1) as u64).read_to_end(&mut buf)?;
                }
                ArchiveFormat::Bz2 => {
                    let dec = BzDecoder::new(BufReader::new(File::open(archive_path)?));
                    dec.take((max_bytes + 1) as u64).read_to_end(&mut buf)?;
                }
                ArchiveFormat::Xz => {
                    let dec = XzReader::new(BufReader::new(File::open(archive_path)?), true);
                    dec.take((max_bytes + 1) as u64).read_to_end(&mut buf)?;
                }
                _ => unreachable!(),
            }
            let total = buf.len() as u64;
            Ok(build_preview(entry_path, &buf, total))
        }
        ArchiveFormat::Tar => {
            read_tar_entry_preview(BufReader::new(File::open(archive_path)?), entry_path, max_bytes)
        }
        ArchiveFormat::TarGz => read_tar_entry_preview(
            GzDecoder::new(BufReader::new(File::open(archive_path)?)),
            entry_path,
            max_bytes,
        ),
        ArchiveFormat::TarBz2 => read_tar_entry_preview(
            BzDecoder::new(BufReader::new(File::open(archive_path)?)),
            entry_path,
            max_bytes,
        ),
        ArchiveFormat::TarXz => read_tar_entry_preview(
            XzReader::new(BufReader::new(File::open(archive_path)?), true),
            entry_path,
            max_bytes,
        ),
        ArchiveFormat::TarZst => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(archive_path)?))?;
            read_tar_entry_preview(dec, entry_path, max_bytes)
        }
        _ => Err(RustyRarError::UnsupportedFormat(
            archive_path.display().to_string(),
        )),
    }
}

fn read_tar_entry_preview<R: Read>(
    reader: R,
    target_path: &str,
    max_bytes: usize,
) -> Result<PreviewContent, RustyRarError> {
    let target_norm = normalize_archive_entry_path(target_path)?;
    let mut archive = Archive::new(reader);
    for entry_res in archive.entries()? {
        let entry = entry_res?;
        let raw_path = entry.path()?.to_string_lossy().into_owned();
        if let Ok(norm) = normalize_archive_entry_path(&raw_path) {
            if norm == target_norm && !entry.header().entry_type().is_dir() {
                let total = entry.header().size().unwrap_or(0);
                let mut buf = Vec::new();
                entry.take((max_bytes + 1) as u64).read_to_end(&mut buf)?;
                return Ok(build_preview(&norm, &buf, total));
            }
        }
    }
    Err(RustyRarError::EntryNotFound(target_path.to_owned()))
}

fn strip_single_ext(path: &Path, suffix: &str) -> String {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("output");
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(suffix) && name.len() > suffix.len() {
        name[..name.len() - suffix.len()].to_owned()
    } else {
        format!("{name}.out")
    }
}
