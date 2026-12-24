use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;

use crate::formats::{build_listing, make_entry, matches_selection};
use crate::model::{
    ArchiveEntry, ArchiveFormat, ArchiveListing, OperationSummary, PreviewContent, TestSummary,
};
use crate::preview::{build_preview, max_preview_bytes_for_entry};
use crate::progress::{CancelToken, ProgressTracker, TrackedWriter};
use crate::security::{normalize_archive_entry_path, sanitize_extract_path};
use crate::RustyRarError;

const SECTOR_SIZE: u64 = 2048;

#[derive(Debug, Clone)]
struct IsoNode {
    path: String,
    is_dir: bool,
    lba: u32,
    size: u32,
    modified: Option<String>,
}

struct IsoDirectoryLocation {
    lba: u32,
    size: u32,
    joliet: bool,
}

fn read_u32_le(buf: &[u8]) -> u32 {
    u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]])
}

fn parse_iso_timestamp(bytes: &[u8]) -> Option<String> {
    if bytes.len() < 7 {
        return None;
    }
    let year = 1900i32 + i32::from(bytes[0]);
    let month = bytes[1];
    let day = bytes[2];
    let hour = bytes[3];
    let min = bytes[4];
    let sec = bytes[5];
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!(
        "{year:04}-{month:02}-{day:02} {hour:02}:{min:02}:{sec:02}"
    ))
}

fn is_joliet_escape(esc: &[u8]) -> bool {
    // Joliet Level 1/2/3 escape sequences in SVD bytes 88..120
    esc.windows(3)
        .any(|w| w == b"%/@" || w == b"%/C" || w == b"%/E")
}

fn locate_root_directory(file: &mut File) -> Result<IsoDirectoryLocation, RustyRarError> {
    let mut pvd_root: Option<IsoDirectoryLocation> = None;
    let mut joliet_root: Option<IsoDirectoryLocation> = None;

    let mut sector = [0u8; SECTOR_SIZE as usize];
    for vd_idx in 0u64..32 {
        let offset = (16 + vd_idx) * SECTOR_SIZE;
        if file.seek(SeekFrom::Start(offset)).is_err() {
            break;
        }
        if file.read_exact(&mut sector).is_err() {
            break;
        }
        if &sector[1..6] != b"CD001" {
            break;
        }
        let vd_type = sector[0];
        if vd_type == 255 {
            break;
        }
        // Root directory record is 34 bytes at offset 156..190
        let root_rec = &sector[156..190];
        let lba = read_u32_le(&root_rec[2..6]);
        let size = read_u32_le(&root_rec[10..14]);

        if vd_type == 1 && pvd_root.is_none() {
            pvd_root = Some(IsoDirectoryLocation {
                lba,
                size,
                joliet: false,
            });
        } else if vd_type == 2 && is_joliet_escape(&sector[88..120]) {
            joliet_root = Some(IsoDirectoryLocation {
                lba,
                size,
                joliet: true,
            });
        }
    }

    joliet_root
        .or(pvd_root)
        .ok_or_else(|| RustyRarError::Other("valid ISO-9660 volume descriptor not found".to_owned()))
}

fn decode_iso_name(raw: &[u8], joliet: bool, is_dir: bool) -> Option<String> {
    if raw.is_empty() || raw == [0x00] || raw == [0x01] {
        return None;
    }
    let mut name = if joliet {
        let mut units = Vec::with_capacity(raw.len() / 2);
        for chunk in raw.chunks_exact(2) {
            units.push(u16::from_be_bytes([chunk[0], chunk[1]]));
        }
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };

    if !is_dir {
        if let Some(idx) = name.rfind(';') {
            name.truncate(idx);
        }
        if name.ends_with('.') && name.len() > 1 {
            name.pop();
        }
    }
    let trimmed = name.trim().to_owned();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        None
    } else {
        Some(trimmed)
    }
}

fn walk_iso_directory(
    file: &mut File,
    lba: u32,
    size: u32,
    joliet: bool,
    prefix: &str,
    visited: &mut HashSet<u32>,
    out: &mut Vec<IsoNode>,
) -> Result<(), RustyRarError> {
    if size == 0 || !visited.insert(lba) {
        return Ok(());
    }
    // Bound directory metadata reads to a sensible cap (16 MB) to defend against malformed images.
    let capped_size = (size as usize).min(16 * 1024 * 1024);
    let mut dir_bytes = vec![0u8; capped_size];
    file.seek(SeekFrom::Start(u64::from(lba) * SECTOR_SIZE))?;
    file.read_exact(&mut dir_bytes)?;

    let mut subdirs: Vec<(u32, u32, String)> = Vec::new();
    let mut pos = 0usize;

    while pos < dir_bytes.len() {
        let rec_len = dir_bytes[pos] as usize;
        if rec_len == 0 {
            // Skip zero padding to the next 2048-byte sector boundary.
            let next_sector = ((pos / SECTOR_SIZE as usize) + 1) * SECTOR_SIZE as usize;
            if next_sector >= dir_bytes.len() {
                break;
            }
            pos = next_sector;
            continue;
        }
        if rec_len < 34 || pos + rec_len > dir_bytes.len() {
            break;
        }

        let rec = &dir_bytes[pos..pos + rec_len];
        let extent_lba = read_u32_le(&rec[2..6]);
        let data_len = read_u32_le(&rec[10..14]);
        let modified = parse_iso_timestamp(&rec[18..25]);
        let flags = rec[25];
        let is_dir = (flags & 0x02) != 0;
        let name_len = rec[32] as usize;
        if 33 + name_len <= rec.len() {
            if let Some(name) = decode_iso_name(&rec[33..33 + name_len], joliet, is_dir) {
                let raw_path = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                if let Ok(norm) = normalize_archive_entry_path(&raw_path) {
                    if !norm.is_empty() {
                        out.push(IsoNode {
                            path: norm.clone(),
                            is_dir,
                            lba: extent_lba,
                            size: if is_dir { 0 } else { data_len },
                            modified,
                        });
                        if is_dir {
                            subdirs.push((extent_lba, data_len, norm));
                        }
                    }
                }
            }
        }

        pos += rec_len;
    }

    for (sub_lba, sub_size, sub_path) in subdirs {
        walk_iso_directory(file, sub_lba, sub_size, joliet, &sub_path, visited, out)?;
    }

    Ok(())
}

fn collect_iso_nodes(path: &Path) -> Result<Vec<IsoNode>, RustyRarError> {
    let mut file = File::open(path)?;
    let root = locate_root_directory(&mut file)?;
    let mut visited = HashSet::new();
    let mut nodes = Vec::new();
    walk_iso_directory(
        &mut file,
        root.lba,
        root.size,
        root.joliet,
        "",
        &mut visited,
        &mut nodes,
    )?;
    Ok(nodes)
}

pub fn list_iso(path: &Path) -> Result<ArchiveListing, RustyRarError> {
    let nodes = collect_iso_nodes(path)?;
    let mut entries: Vec<ArchiveEntry> = Vec::with_capacity(nodes.len());
    for n in nodes {
        entries.push(make_entry(
            &n.path,
            n.is_dir,
            u64::from(n.size),
            Some(u64::from(n.size)),
            n.modified,
            false,
            Some("ISO-9660".to_owned()),
            None,
        )?);
    }
    build_listing(path, ArchiveFormat::Iso, entries)
}

pub fn extract_iso(
    archive_path: &Path,
    dest_dir: &Path,
    selected: &[String],
    overwrite: bool,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<OperationSummary, RustyRarError> {
    cancel.check()?;
    fs::create_dir_all(dest_dir)?;

    let nodes = collect_iso_nodes(archive_path)?;
    let matching: Vec<&IsoNode> = nodes
        .iter()
        .filter(|n| matches_selection(&n.path, selected))
        .collect();
    let file_count = matching.iter().filter(|n| !n.is_dir).count() as u64;
    let total_bytes: u64 = matching
        .iter()
        .filter(|n| !n.is_dir)
        .map(|n| u64::from(n.size))
        .sum();
    tracker.set_totals(file_count, total_bytes);

    let mut file = File::open(archive_path)?;

    for node in matching {
        cancel.check()?;
        let target = sanitize_extract_path(dest_dir, &node.path)?;
        tracker.set_current_file(&node.path);

        if node.is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        if target.exists() && !overwrite {
            return Err(RustyRarError::AlreadyExists(target.display().to_string()));
        }

        file.seek(SeekFrom::Start(u64::from(node.lba) * SECTOR_SIZE))?;
        let mut slice = (&mut file).take(u64::from(node.size));
        let mut out = TrackedWriter::new(BufWriter::new(File::create(&target)?), tracker, cancel);
        io::copy(&mut slice, &mut out)?;
        out.flush()?;
        tracker.inc_files(1);
    }

    tracker.finish();
    let snap = tracker.snapshot();
    Ok(OperationSummary {
        output_path: dest_dir.to_path_buf(),
        format: ArchiveFormat::Iso,
        files_processed: snap.files_done,
        bytes_processed: snap.bytes_done,
        elapsed_ms: snap.elapsed_ms,
        average_speed_mb_s: snap.speed_mb_s,
        split_parts: None,
    })
}

pub fn test_iso(
    archive_path: &Path,
    tracker: &ProgressTracker,
    cancel: &CancelToken,
) -> Result<TestSummary, RustyRarError> {
    cancel.check()?;
    let nodes = collect_iso_nodes(archive_path)?;
    let file_count = nodes.iter().filter(|n| !n.is_dir).count() as u64;
    let total_bytes: u64 = nodes
        .iter()
        .filter(|n| !n.is_dir)
        .map(|n| u64::from(n.size))
        .sum();
    tracker.set_totals(file_count, total_bytes);

    let mut file = File::open(archive_path)?;
    let mut files = 0u64;
    let mut verified = 0u64;

    for node in &nodes {
        cancel.check()?;
        let _ = normalize_archive_entry_path(&node.path)?;
        if node.is_dir {
            continue;
        }
        tracker.set_current_file(&node.path);
        file.seek(SeekFrom::Start(u64::from(node.lba) * SECTOR_SIZE))?;
        let mut slice = (&mut file).take(u64::from(node.size));
        let mut sink = TrackedWriter::new(io::sink(), tracker, cancel);
        let copied = io::copy(&mut slice, &mut sink)?;
        if copied != u64::from(node.size) {
            return Err(RustyRarError::Other(format!(
                "ISO entry '{}' truncated ({copied}/{} bytes)",
                node.path, node.size
            )));
        }
        verified = verified.saturating_add(copied);
        files += 1;
        tracker.inc_files(1);
    }

    tracker.finish();
    Ok(TestSummary {
        archive_path: archive_path.to_path_buf(),
        format: ArchiveFormat::Iso,
        files_tested: files,
        bytes_verified: verified,
        elapsed_ms: tracker.elapsed().as_millis() as u64,
        ok: true,
    })
}

pub fn preview_iso(archive_path: &Path, entry_path: &str) -> Result<PreviewContent, RustyRarError> {
    let target_norm = normalize_archive_entry_path(entry_path)?;
    let nodes = collect_iso_nodes(archive_path)?;
    let node = nodes
        .into_iter()
        .find(|n| !n.is_dir && n.path == target_norm)
        .ok_or_else(|| RustyRarError::EntryNotFound(entry_path.to_owned()))?;

    let max_bytes = max_preview_bytes_for_entry(&node.path);
    let read_len = u64::from(node.size).min((max_bytes + 1) as u64);
    let mut file = File::open(archive_path)?;
    file.seek(SeekFrom::Start(u64::from(node.lba) * SECTOR_SIZE))?;
    let mut buf = Vec::with_capacity(read_len as usize);
    (&mut file).take(read_len).read_to_end(&mut buf)?;
    Ok(build_preview(&node.path, &buf, u64::from(node.size)))
}

/// Locate an ISO entry's byte offset & size for streaming hash computation.
pub fn locate_iso_entry(
    archive_path: &Path,
    target_norm: &str,
) -> Result<(u64, u64), RustyRarError> {
    let nodes = collect_iso_nodes(archive_path)?;
    let node = nodes
        .into_iter()
        .find(|n| !n.is_dir && n.path == target_norm)
        .ok_or_else(|| RustyRarError::EntryNotFound(target_norm.to_owned()))?;
    Ok((u64::from(node.lba) * SECTOR_SIZE, u64::from(node.size)))
}
