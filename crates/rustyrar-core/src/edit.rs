use sevenz_rust::{
    AesEncoderOptions, Password, SevenZArchiveEntry, SevenZReader, SevenZWriter,
};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::Path;
use zip::{AesMode, ZipArchive, ZipWriter};

use crate::detect::detect_format;
use crate::formats::sevenz_fmt::build_7z_method;
use crate::formats::zip_fmt::build_zip_file_options;
use crate::formats::{collect_input_items, matches_selection};
use crate::model::{ArchiveFormat, EditArchiveOptions, OperationSummary};
use crate::progress::{CancelToken, ProgressTracker, TrackedWriter};
use crate::security::normalize_archive_entry_path;
use crate::RustyRarError;

/// Edit an existing `.zip` or `.7z` archive in-place (add files/folders, delete entries, rename entries).
/// For `.zip`, untouched entries are copied raw without decompression/recompression.
pub fn edit_archive(
    opts: &EditArchiveOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    cancel.check()?;
    let format = detect_format(&opts.archive_path)?;
    match format {
        ArchiveFormat::Zip => edit_zip(opts, tracker, cancel),
        ArchiveFormat::SevenZ => edit_7z(opts, tracker, cancel),
        _ => Err(RustyRarError::UnsupportedFormat(format!(
            "in-archive editing is supported for ZIP and 7Z archives (got {})",
            format.label()
        ))),
    }
}

fn apply_rename(norm: &str, renames: &[(String, String)]) -> Result<String, RustyRarError> {
    for (old_raw, new_raw) in renames {
        let old_norm = normalize_archive_entry_path(old_raw)?;
        let new_norm = normalize_archive_entry_path(new_raw)?;
        if old_norm.is_empty() || new_norm.is_empty() {
            continue;
        }
        if norm == old_norm {
            return Ok(new_norm);
        }
        let prefix = format!("{old_norm}/");
        if let Some(rest) = norm.strip_prefix(&prefix) {
            return Ok(format!("{new_norm}/{rest}"));
        }
    }
    Ok(norm.to_owned())
}

fn join_subpath(subpath: &str, entry_rel: &str) -> Result<String, RustyRarError> {
    let clean_sub = normalize_archive_entry_path(subpath)?;
    let clean_rel = normalize_archive_entry_path(entry_rel)?;
    if clean_sub.is_empty() {
        Ok(clean_rel)
    } else if clean_rel.is_empty() {
        Ok(clean_sub)
    } else {
        Ok(format!("{clean_sub}/{clean_rel}"))
    }
}

fn atomic_replace(temp_path: &Path, target_path: &Path) -> Result<(), RustyRarError> {
    #[cfg(windows)]
    {
        // On Windows `fs::rename` fails if destination exists; remove via backup swap.
        let backup = target_path.with_extension("rustyrar_bak");
        let _ = fs::remove_file(&backup);
        fs::rename(target_path, &backup)?;
        if let Err(e) = fs::rename(temp_path, target_path) {
            let _ = fs::rename(&backup, target_path);
            return Err(e.into());
        }
        let _ = fs::remove_file(&backup);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        fs::rename(temp_path, target_path)?;
        Ok(())
    }
}

fn edit_zip(
    opts: &EditArchiveOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    let parent = opts
        .archive_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp_file = tempfile::NamedTempFile::new_in(parent)?;
    let temp_path = temp_file.path().to_path_buf();
    // Keep path alive while we write with our own handle; persist on success.
    drop(temp_file);

    let add_items = if opts.add_files.is_empty() {
        Vec::new()
    } else {
        collect_input_items(&opts.add_files)?.0
    };

    let mut written_paths: HashSet<String> = HashSet::new();
    let new_paths_set: HashSet<String> = add_items
        .iter()
        .filter_map(|item| join_subpath(&opts.target_subpath, &item.archive_path).ok())
        .collect();

    let result = (|| -> Result<OperationSummary, RustyRarError> {
        let mut src = ZipArchive::new(BufReader::with_capacity(
            1024 * 1024,
            File::open(&opts.archive_path)?,
        ))?;
        let out_file = BufWriter::with_capacity(1024 * 1024, File::create(&temp_path)?);
        let mut writer = ZipWriter::new(out_file);

        let total_files = src.len() as u64 + add_items.iter().filter(|i| !i.is_dir).count() as u64;
        tracker.set_totals(total_files, 0);

        for i in 0..src.len() {
            cancel.check()?;
            let raw_entry = src.by_index_raw(i)?;
            let raw_name = raw_entry.name()?.into_owned();
            let is_dir = raw_name.ends_with('/');
            let norm = normalize_archive_entry_path(&raw_name)?;
            if norm.is_empty() {
                continue;
            }
            if !opts.delete_entries.is_empty() && matches_selection(&norm, &opts.delete_entries) {
                continue;
            }
            let target_norm = apply_rename(&norm, &opts.renames)?;
            // If a newly added file replaces an existing path, skip the old copy.
            if new_paths_set.contains(&target_norm) {
                continue;
            }
            if !written_paths.insert(target_norm.clone()) {
                continue;
            }
            tracker.set_current_file(&target_norm);
            let final_name = if is_dir {
                format!("{target_norm}/")
            } else {
                target_norm
            };
            let comp_size = raw_entry.compressed_size();
            if final_name == raw_name {
                writer.raw_copy_file(raw_entry)?;
            } else {
                writer.raw_copy_file_rename(raw_entry, final_name)?;
            }
            tracker.inc_bytes(comp_size);
            if !is_dir {
                tracker.inc_files(1);
            }
        }
        drop(src);

        // Append newly added files / folders
        let pw = opts.password.as_deref().filter(|s| !s.is_empty());
        let base_options = build_zip_file_options(opts.level, opts.method)?;
        let file_options = if let Some(p) = pw {
            base_options.with_aes_encryption(AesMode::Aes256, p)
        } else {
            base_options
        };

        let mut buf = vec![0u8; 1024 * 1024];
        for item in &add_items {
            cancel.check()?;
            let target_path = join_subpath(&opts.target_subpath, &item.archive_path)?;
            if target_path.is_empty() || !written_paths.insert(target_path.clone()) {
                continue;
            }
            tracker.set_current_file(&target_path);
            if item.is_dir {
                writer.add_directory(&target_path, zip::write::SimpleFileOptions::default())?;
                continue;
            }
            let file_opts = if item.size > u32::MAX as u64 {
                file_options.large_file(true)
            } else {
                file_options
            };
            writer.start_file(&target_path, file_opts)?;
            let mut f = BufReader::with_capacity(1024 * 1024, File::open(&item.disk_path)?);
            let mut tw = TrackedWriter::new(&mut writer, tracker, cancel);
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                tw.write_all(&buf[..n])?;
            }
            tracker.inc_files(1);
        }

        writer.finish()?;
        atomic_replace(&temp_path, &opts.archive_path)?;
        tracker.finish();
        let snap = tracker.snapshot();
        Ok(OperationSummary {
            output_path: opts.archive_path.clone(),
            format: ArchiveFormat::Zip,
            files_processed: snap.files_done,
            bytes_processed: snap.bytes_done,
            elapsed_ms: snap.elapsed_ms,
            average_speed_mb_s: snap.speed_mb_s,
            split_parts: None,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

fn edit_7z(
    opts: &EditArchiveOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    let parent = opts
        .archive_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp_file = tempfile::NamedTempFile::new_in(parent)?;
    let temp_path = temp_file.path().to_path_buf();
    drop(temp_file);

    let add_items = if opts.add_files.is_empty() {
        Vec::new()
    } else {
        collect_input_items(&opts.add_files)?.0
    };
    let new_paths_set: HashSet<String> = add_items
        .iter()
        .filter_map(|item| join_subpath(&opts.target_subpath, &item.archive_path).ok())
        .collect();

    let pw_opt = opts.password.as_deref().filter(|s| !s.is_empty());
    let result = (|| -> Result<OperationSummary, RustyRarError> {
        let read_pw = pw_opt.map(Password::from).unwrap_or_else(Password::empty);
        let mut reader = SevenZReader::open(&opts.archive_path, read_pw).map_err(|e| {
            let lower = e.to_string().to_ascii_lowercase();
            if lower.contains("password") {
                if pw_opt.is_some() {
                    RustyRarError::InvalidPassword
                } else {
                    RustyRarError::PasswordRequired
                }
            } else {
                RustyRarError::SevenZ(e.to_string())
            }
        })?;

        let mut writer = SevenZWriter::create(&temp_path)
            .map_err(|e| RustyRarError::SevenZ(e.to_string()))?;
        let base_method = build_7z_method(opts.level, opts.method)?;
        if let Some(p) = pw_opt {
            writer.set_content_methods(vec![
                AesEncoderOptions::new(Password::from(p)).into(),
                base_method,
            ]);
        } else {
            writer.set_content_methods(vec![base_method]);
        }

        let staging = tempfile::tempdir()?;
        let mut written_paths: HashSet<String> = HashSet::new();
        let total_files = reader
            .archive()
            .files
            .iter()
            .filter(|f| !f.is_directory())
            .count() as u64
            + add_items.iter().filter(|i| !i.is_dir).count() as u64;
        tracker.set_totals(total_files, 0);

        reader
            .for_each_entries(|entry, r| {
                if cancel.is_cancelled() {
                    return Err(sevenz_rust::Error::other("operation cancelled"));
                }
                let raw_name = entry.name().to_owned();
                let norm = normalize_archive_entry_path(&raw_name)
                    .map_err(|e| sevenz_rust::Error::other(e.to_string()))?;
                if norm.is_empty()
                    || (!opts.delete_entries.is_empty()
                        && matches_selection(&norm, &opts.delete_entries))
                {
                    if !entry.is_directory() {
                        io::copy(r, &mut io::sink())?;
                    }
                    return Ok(true);
                }
                let target_norm = apply_rename(&norm, &opts.renames)
                    .map_err(|e| sevenz_rust::Error::other(e.to_string()))?;
                if new_paths_set.contains(&target_norm) || !written_paths.insert(target_norm.clone()) {
                    if !entry.is_directory() {
                        io::copy(r, &mut io::sink())?;
                    }
                    return Ok(true);
                }
                tracker.set_current_file(&target_norm);
                let mut new_entry = SevenZArchiveEntry::default();
                new_entry.name = target_norm;
                new_entry.is_directory = entry.is_directory();
                new_entry.has_stream = !entry.is_directory();
                if entry.is_directory() {
                    writer.push_archive_entry::<File>(new_entry, None)?;
                } else {
                    let tmp_blob = staging.path().join("entry.bin");
                    {
                        let mut f = BufWriter::new(File::create(&tmp_blob)?);
                        io::copy(r, &mut f)?;
                        f.flush()?;
                    }
                    let size = fs::metadata(&tmp_blob)?.len();
                    let f = File::open(&tmp_blob)?;
                    writer.push_archive_entry(new_entry, Some(f))?;
                    let _ = fs::remove_file(&tmp_blob);
                    tracker.inc_bytes(size);
                    tracker.inc_files(1);
                }
                Ok(true)
            })
            .map_err(|e| {
                if cancel.is_cancelled() {
                    RustyRarError::Cancelled
                } else {
                    RustyRarError::SevenZ(e.to_string())
                }
            })?;
        drop(reader);

        for item in &add_items {
            cancel.check()?;
            let target_path = join_subpath(&opts.target_subpath, &item.archive_path)?;
            if target_path.is_empty() || !written_paths.insert(target_path.clone()) {
                continue;
            }
            tracker.set_current_file(&target_path);
            let entry = SevenZArchiveEntry::from_path(&item.disk_path, target_path);
            if item.is_dir {
                writer
                    .push_archive_entry::<File>(entry, None)
                    .map_err(|e| RustyRarError::SevenZ(e.to_string()))?;
            } else {
                let f = File::open(&item.disk_path)?;
                writer
                    .push_archive_entry(entry, Some(f))
                    .map_err(|e| RustyRarError::SevenZ(e.to_string()))?;
                tracker.inc_bytes(item.size);
                tracker.inc_files(1);
            }
        }

        writer.finish()?;
        atomic_replace(&temp_path, &opts.archive_path)?;
        tracker.finish();
        let snap = tracker.snapshot();
        Ok(OperationSummary {
            output_path: opts.archive_path.clone(),
            format: ArchiveFormat::SevenZ,
            files_processed: snap.files_done,
            bytes_processed: snap.bytes_done,
            elapsed_ms: snap.elapsed_ms,
            average_speed_mb_s: snap.speed_mb_s,
            split_parts: None,
        })
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}
