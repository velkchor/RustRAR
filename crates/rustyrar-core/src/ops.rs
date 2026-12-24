use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::detect::{archive_folder_stem, detect_format};
use crate::formats::{iso_fmt, rar_fmt, sevenz_fmt, tar_fmt, zip_fmt, zstd_fmt};
use crate::model::{
    ArchiveFormat, ArchiveListing, ConvertOptions, CreateOptions, ExtractOptions, ExtractTarget,
    OperationSummary, PreviewContent, TestSummary,
};
use crate::progress::{CancelToken, ProgressTracker};
use crate::split::{resolve_archive_path, split_file_into_volumes};
use crate::RustyRarError;

/// Inspect an archive's contents without extracting it to disk.
/// Automatically joins `.001`, `.002`, ... split archives transparently.
pub fn list_archive(
    archive_path: &Path,
    password: Option<&str>,
) -> Result<ArchiveListing, RustyRarError> {
    let resolved = resolve_archive_path(archive_path)?;
    let eff_path = resolved.path();
    let format = detect_format(eff_path)?;
    let mut listing = match format {
        ArchiveFormat::Zip => zip_fmt::list_zip(eff_path, password),
        ArchiveFormat::SevenZ => sevenz_fmt::list_7z(eff_path, password),
        ArchiveFormat::Rar => rar_fmt::list_rar(eff_path, password),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst
        | ArchiveFormat::Gz
        | ArchiveFormat::Bz2
        | ArchiveFormat::Xz => tar_fmt::list_tar(eff_path, format),
        ArchiveFormat::Zst => zstd_fmt::list_zst(eff_path),
        ArchiveFormat::Iso => iso_fmt::list_iso(eff_path),
    }?;
    listing.archive_path = archive_path.to_path_buf();
    if let Some(parts) = resolved.part_count() {
        listing.format_label = format!("{} ({parts} parts)", format.label());
    }
    Ok(listing)
}

/// Resolve the effective output directory for `ExtractTarget` (non-smart fallback for Smart -> ToFolder).
pub fn resolve_extract_destination(archive_path: &Path, target: &ExtractTarget) -> PathBuf {
    let parent = archive_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    match target {
        ExtractTarget::Here => parent.to_path_buf(),
        ExtractTarget::ToFolder | ExtractTarget::Smart => {
            parent.join(archive_folder_stem(archive_path))
        }
        ExtractTarget::Custom(path) => path.clone(),
    }
}

/// Decide Smart Extract destination: if the archive has a single root directory containing
/// everything (no loose sibling files at root), extract directly to `parent` to avoid `foo/foo/`.
/// Otherwise extract into `parent/<archive_stem>/`.
fn resolve_smart_extract_destination(
    original_archive_path: &Path,
    effective_archive_path: &Path,
    format: ArchiveFormat,
    password: Option<&str>,
    selected_entries: &[String],
) -> PathBuf {
    let parent = original_archive_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));

    // If user selected specific entries, extract into archive folder to keep workspace tidy.
    if !selected_entries.is_empty() {
        return parent.join(archive_folder_stem(original_archive_path));
    }

    let listing_res = match format {
        ArchiveFormat::Zip => zip_fmt::list_zip(effective_archive_path, password),
        ArchiveFormat::SevenZ => sevenz_fmt::list_7z(effective_archive_path, password),
        ArchiveFormat::Rar => rar_fmt::list_rar(effective_archive_path, password),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst
        | ArchiveFormat::Gz
        | ArchiveFormat::Bz2
        | ArchiveFormat::Xz => tar_fmt::list_tar(effective_archive_path, format),
        ArchiveFormat::Zst => zstd_fmt::list_zst(effective_archive_path),
        ArchiveFormat::Iso => iso_fmt::list_iso(effective_archive_path),
    };

    if let Ok(listing) = listing_res {
        let mut root_names: HashSet<&str> = HashSet::new();
        let mut root_is_dir = false;
        let mut has_root_file = false;

        for e in &listing.entries {
            let trimmed = e.path.trim_matches('/');
            if trimmed.is_empty() {
                continue;
            }
            if let Some((first, _rest)) = trimmed.split_once('/') {
                root_names.insert(first);
                root_is_dir = true;
            } else {
                root_names.insert(trimmed);
                if e.is_dir {
                    root_is_dir = true;
                } else {
                    has_root_file = true;
                }
            }
            if root_names.len() > 1 {
                break;
            }
        }

        if root_names.len() == 1 && root_is_dir && !has_root_file {
            return parent.to_path_buf();
        }
    }

    parent.join(archive_folder_stem(original_archive_path))
}

/// Extract an archive (full or selected entries) with Zip-Slip protection, Smart Extract,
/// automatic `.001` split joining, progress tracking, and cooperative cancellation.
pub fn extract_archive(
    opts: &ExtractOptions,
    threads: usize,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    let resolved = resolve_archive_path(&opts.archive_path)?;
    let eff_path = resolved.path();
    let format = detect_format(eff_path)?;
    let pw = opts.password.as_deref().filter(|s| !s.is_empty());

    let dest_dir = match &opts.target {
        ExtractTarget::Smart => resolve_smart_extract_destination(
            &opts.archive_path,
            eff_path,
            format,
            pw,
            &opts.selected_entries,
        ),
        other => resolve_extract_destination(&opts.archive_path, other),
    };

    match format {
        ArchiveFormat::Zip => zip_fmt::extract_zip(
            eff_path,
            &dest_dir,
            pw,
            &opts.selected_entries,
            opts.overwrite,
            threads,
            tracker,
            cancel,
        ),
        ArchiveFormat::SevenZ => sevenz_fmt::extract_7z(
            eff_path,
            &dest_dir,
            pw,
            &opts.selected_entries,
            opts.overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::Rar => rar_fmt::extract_rar(
            eff_path,
            &dest_dir,
            pw,
            &opts.selected_entries,
            opts.overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst
        | ArchiveFormat::Gz
        | ArchiveFormat::Bz2
        | ArchiveFormat::Xz => tar_fmt::extract_tar(
            eff_path,
            &dest_dir,
            format,
            &opts.selected_entries,
            opts.overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::Zst => zstd_fmt::extract_zst(
            eff_path,
            &dest_dir,
            opts.overwrite,
            tracker,
            cancel,
        ),
        ArchiveFormat::Iso => iso_fmt::extract_iso(
            eff_path,
            &dest_dir,
            &opts.selected_entries,
            opts.overwrite,
            tracker,
            cancel,
        ),
    }
}

/// Create an archive (`.zip`, `.7z`, `.tar`, `.tar.gz`, `.tar.zst`, `.gz`, `.zst`) with selectable
/// compression algorithms, levels, multi-threading, optional AES-256 encryption, and optional
/// `.001`/`.002` multi-volume splitting.
pub fn create_archive(
    opts: &CreateOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    if !opts.format.supports_create() {
        return Err(RustyRarError::UnsupportedFormat(format!(
            "creating {} archives is not supported (RAR is extract-only)",
            opts.format.label()
        )));
    }
    let pw = opts.password.as_deref().filter(|s| !s.is_empty());
    if pw.is_some() && !opts.format.supports_encryption() {
        return Err(RustyRarError::InvalidInput(format!(
            "{} format does not support AES-256 encryption; choose ZIP or 7Z",
            opts.format.label()
        )));
    }

    let split_size = opts.split_size_bytes.filter(|&s| s > 0);
    let temp_dir_guard = if split_size.is_some() {
        Some(tempfile::tempdir()?)
    } else {
        None
    };

    let build_target_path: PathBuf = if let Some(ref td) = temp_dir_guard {
        let name = opts
            .output_path
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("archive.bin"));
        td.path().join(name)
    } else {
        opts.output_path.clone()
    };

    let mut summary = match opts.format {
        ArchiveFormat::Zip => zip_fmt::create_zip(
            &opts.inputs,
            &build_target_path,
            opts.level,
            opts.method,
            pw,
            opts.threads,
            tracker,
            cancel,
        ),
        ArchiveFormat::SevenZ => sevenz_fmt::create_7z(
            &opts.inputs,
            &build_target_path,
            opts.level,
            opts.method,
            pw,
            opts.solid,
            tracker,
            cancel,
        ),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::Gz
        | ArchiveFormat::Bz2
        | ArchiveFormat::Xz => tar_fmt::create_tar_or_gz(
            &opts.inputs,
            &build_target_path,
            opts.format,
            opts.level,
            tracker,
            cancel,
        ),
        ArchiveFormat::Zst | ArchiveFormat::TarZst => zstd_fmt::create_zst(
            &opts.inputs,
            &build_target_path,
            opts.format,
            opts.level,
            opts.threads,
            tracker,
            cancel,
        ),
        ArchiveFormat::Rar | ArchiveFormat::Iso => Err(RustyRarError::UnsupportedFormat(format!(
            "creating {} archives is not supported (read-only)",
            opts.format.label()
        ))),
    }?;

    if let Some(chunk_size) = split_size {
        let (first_part, parts) =
            split_file_into_volumes(&build_target_path, &opts.output_path, chunk_size)?;
        summary.output_path = first_part;
        summary.split_parts = Some(parts);
    }

    Ok(summary)
}

/// Convert any readable archive (including `.rar` and `.001` split archives) into another format,
/// compression method, level, encryption password, or split volume size.
pub fn convert_archive(
    opts: &ConvertOptions,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    cancel.check()?;
    if !opts.target_format.supports_create() {
        return Err(RustyRarError::UnsupportedFormat(format!(
            "cannot convert to {} format",
            opts.target_format.label()
        )));
    }

    let staging = tempfile::tempdir()?;
    let extract_opts = ExtractOptions {
        archive_path: opts.source_path.clone(),
        target: ExtractTarget::Custom(staging.path().to_path_buf()),
        password: opts.source_password.clone(),
        selected_entries: Vec::new(),
        overwrite: true,
    };

    let extract_tracker = ProgressTracker::new("convert", 0, 0, |_| {});
    extract_archive(&extract_opts, opts.threads, &extract_tracker, cancel)?;
    cancel.check()?;

    let mut top_inputs = Vec::new();
    for entry in fs::read_dir(staging.path())? {
        let entry = entry?;
        top_inputs.push(entry.path());
    }
    if top_inputs.is_empty() {
        return Err(RustyRarError::InvalidInput(
            "source archive is empty; nothing to convert".to_owned(),
        ));
    }

    let create_opts = CreateOptions {
        inputs: top_inputs,
        output_path: opts.output_path.clone(),
        format: opts.target_format,
        level: opts.level,
        method: opts.method,
        password: opts.target_password.clone(),
        threads: opts.threads,
        split_size_bytes: opts.split_size_bytes,
        solid: opts.solid,
    };

    create_archive(&create_opts, tracker, cancel)
}

/// Verify archive readability, path safety, and decompression checksums without writing files.
pub fn test_archive(
    archive_path: &Path,
    password: Option<&str>,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<TestSummary, RustyRarError> {
    let resolved = resolve_archive_path(archive_path)?;
    let eff_path = resolved.path();
    let format = detect_format(eff_path)?;
    let pw = password.filter(|s| !s.is_empty());
    let mut summary = match format {
        ArchiveFormat::Zip => zip_fmt::test_zip(eff_path, pw, tracker, cancel),
        ArchiveFormat::SevenZ => sevenz_fmt::test_7z(eff_path, pw, tracker, cancel),
        ArchiveFormat::Rar => rar_fmt::test_rar(eff_path, pw, tracker, cancel),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst
        | ArchiveFormat::Gz
        | ArchiveFormat::Bz2
        | ArchiveFormat::Xz => tar_fmt::test_tar(eff_path, format, tracker, cancel),
        ArchiveFormat::Zst => zstd_fmt::test_zst(eff_path, tracker, cancel),
        ArchiveFormat::Iso => iso_fmt::test_iso(eff_path, tracker, cancel),
    }?;
    summary.archive_path = archive_path.to_path_buf();
    Ok(summary)
}

/// Read an archive entry into memory (bounded to preview caps) for in-app text/code/image/PDF preview.
pub fn preview_entry(
    archive_path: &Path,
    entry_path: &str,
    password: Option<&str>,
) -> Result<PreviewContent, RustyRarError> {
    let resolved = resolve_archive_path(archive_path)?;
    let eff_path = resolved.path();
    let format = detect_format(eff_path)?;
    let pw = password.filter(|s| !s.is_empty());
    match format {
        ArchiveFormat::Zip => zip_fmt::preview_zip(eff_path, entry_path, pw),
        ArchiveFormat::SevenZ => sevenz_fmt::preview_7z(eff_path, entry_path, pw),
        ArchiveFormat::Rar => rar_fmt::preview_rar(eff_path, entry_path, pw),
        ArchiveFormat::Tar
        | ArchiveFormat::TarGz
        | ArchiveFormat::TarBz2
        | ArchiveFormat::TarXz
        | ArchiveFormat::TarZst
        | ArchiveFormat::Gz
        | ArchiveFormat::Bz2
        | ArchiveFormat::Xz => tar_fmt::preview_tar_or_gz(eff_path, format, entry_path),
        ArchiveFormat::Zst => zstd_fmt::preview_zst(eff_path, entry_path),
        ArchiveFormat::Iso => iso_fmt::preview_iso(eff_path, entry_path),
    }
}
