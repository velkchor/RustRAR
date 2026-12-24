use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::model::{ArchiveDiffReport, ArchiveEntry, DiffEntry, DiffStatus};
use crate::ops::list_archive;
use crate::RustyRarError;

/// Compare two archives (same or different formats) and classify entries into
/// Added, Removed, Modified (size or CRC32 mismatch), and Unchanged.
pub fn diff_archives(
    left_path: &Path,
    right_path: &Path,
    left_password: Option<&str>,
    right_password: Option<&str>,
) -> Result<ArchiveDiffReport, RustyRarError> {
    let left_listing = list_archive(left_path, left_password)?;
    let right_listing = list_archive(right_path, right_password)?;

    let left_map: BTreeMap<String, &ArchiveEntry> = left_listing
        .entries
        .iter()
        .map(|e| (e.path.clone(), e))
        .collect();
    let right_map: BTreeMap<String, &ArchiveEntry> = right_listing
        .entries
        .iter()
        .map(|e| (e.path.clone(), e))
        .collect();

    let mut all_paths: BTreeSet<String> = BTreeSet::new();
    all_paths.extend(left_map.keys().cloned());
    all_paths.extend(right_map.keys().cloned());

    let mut added_count = 0usize;
    let mut removed_count = 0usize;
    let mut modified_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut entries = Vec::with_capacity(all_paths.len());

    for path in all_paths {
        match (left_map.get(&path), right_map.get(&path)) {
            (None, Some(r)) => {
                added_count += 1;
                entries.push(DiffEntry {
                    path,
                    is_dir: r.is_dir,
                    status: DiffStatus::Added,
                    left_size: None,
                    right_size: Some(r.size),
                    left_crc32: None,
                    right_crc32: r.crc32,
                    size_delta: r.size as i64,
                });
            }
            (Some(l), None) => {
                removed_count += 1;
                entries.push(DiffEntry {
                    path,
                    is_dir: l.is_dir,
                    status: DiffStatus::Removed,
                    left_size: Some(l.size),
                    right_size: None,
                    left_crc32: l.crc32,
                    right_crc32: None,
                    size_delta: -(l.size as i64),
                });
            }
            (Some(l), Some(r)) => {
                let kind_changed = l.is_dir != r.is_dir;
                let size_changed = !l.is_dir && l.size != r.size;
                let crc_changed = !l.is_dir
                    && l.crc32.is_some()
                    && r.crc32.is_some()
                    && l.crc32 != r.crc32;
                let status = if kind_changed || size_changed || crc_changed {
                    modified_count += 1;
                    DiffStatus::Modified
                } else {
                    unchanged_count += 1;
                    DiffStatus::Unchanged
                };
                entries.push(DiffEntry {
                    path,
                    is_dir: r.is_dir,
                    status,
                    left_size: Some(l.size),
                    right_size: Some(r.size),
                    left_crc32: l.crc32,
                    right_crc32: r.crc32,
                    size_delta: (r.size as i64) - (l.size as i64),
                });
            }
            (None, None) => {}
        }
    }

    // Order changed entries first for immediate visual scan: Modified -> Added -> Removed -> Unchanged.
    entries.sort_by(|a, b| {
        status_rank(a.status)
            .cmp(&status_rank(b.status))
            .then_with(|| a.path.cmp(&b.path))
    });

    Ok(ArchiveDiffReport {
        left_path: left_path.to_path_buf(),
        right_path: right_path.to_path_buf(),
        left_format: left_listing.format,
        right_format: right_listing.format,
        added_count,
        removed_count,
        modified_count,
        unchanged_count,
        left_total_bytes: left_listing.total_uncompressed,
        right_total_bytes: right_listing.total_uncompressed,
        entries,
    })
}

fn status_rank(s: DiffStatus) -> u8 {
    match s {
        DiffStatus::Modified => 0,
        DiffStatus::Added => 1,
        DiffStatus::Removed => 2,
        DiffStatus::Unchanged => 3,
    }
}
