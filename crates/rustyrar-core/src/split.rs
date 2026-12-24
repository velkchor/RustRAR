use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use crate::detect::strip_split_suffix;
use crate::RustyRarError;

/// Holds either a borrowed original path or a temporary reassembled archive built from `.001`, `.002`, ... parts.
pub enum ResolvedArchive<'a> {
    Direct(&'a Path),
    Reassembled {
        _temp_dir: tempfile::TempDir,
        path: PathBuf,
        part_count: usize,
    },
}

impl<'a> ResolvedArchive<'a> {
    pub fn path(&self) -> &Path {
        match self {
            Self::Direct(p) => p,
            Self::Reassembled { path, .. } => path.as_path(),
        }
    }

    pub fn part_count(&self) -> Option<usize> {
        match self {
            Self::Direct(_) => None,
            Self::Reassembled { part_count, .. } => Some(*part_count),
        }
    }
}

/// Find sequential split parts (`.001`, `.002`, ...) for a given split archive part path.
pub fn find_split_parts(path: &Path) -> Option<(String, Vec<PathBuf>)> {
    let file_name = path.file_name()?.to_str()?;
    let base_name = strip_split_suffix(file_name)?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));

    let first = parent.join(format!("{base_name}.001"));
    if !first.exists() {
        return None;
    }

    let mut parts = Vec::new();
    for idx in 1u32..=999 {
        let candidate = parent.join(format!("{base_name}.{idx:03}"));
        if candidate.exists() {
            parts.push(candidate);
        } else {
            break;
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some((base_name.to_owned(), parts))
    }
}

/// Resolve an archive path: if it is a `.001`/`.002` split volume, transparently join all parts
/// into a temporary file so any format reader can inspect, test, preview, or extract it.
pub fn resolve_archive_path<'a>(path: &'a Path) -> Result<ResolvedArchive<'a>, RustyRarError> {
    let Some((base_name, parts)) = find_split_parts(path) else {
        return Ok(ResolvedArchive::Direct(path));
    };

    let temp_dir = tempfile::tempdir()?;
    let combined_path = temp_dir.path().join(&base_name);
    let mut out = BufWriter::with_capacity(1024 * 1024, File::create(&combined_path)?);
    let mut buf = vec![0u8; 1024 * 1024];

    for part in &parts {
        let mut reader = BufReader::with_capacity(1024 * 1024, File::open(part)?);
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?;
        }
    }
    out.flush()?;

    Ok(ResolvedArchive::Reassembled {
        _temp_dir: temp_dir,
        path: combined_path,
        part_count: parts.len(),
    })
}

/// Split an archive file into `.001`, `.002`, ... chunks of at most `chunk_size` bytes.
/// Returns the path to `.001` and the total number of parts created.
pub fn split_file_into_volumes(
    source_file: &Path,
    base_output_path: &Path,
    chunk_size: u64,
) -> Result<(PathBuf, usize), RustyRarError> {
    if chunk_size < 1024 {
        return Err(RustyRarError::InvalidInput(
            "split volume size must be at least 1 KB".to_owned(),
        ));
    }

    let parent = base_output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let base_name = base_output_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| RustyRarError::InvalidInput("invalid output archive name".to_owned()))?;

    let mut reader = BufReader::with_capacity(1024 * 1024, File::open(source_file)?);
    let mut buf = vec![0u8; 1024 * 1024];
    let mut part_idx: usize = 0;
    let mut first_part_path: Option<PathBuf> = None;

    loop {
        let mut written_in_part: u64 = 0;
        let mut part_writer: Option<BufWriter<File>> = None;

        while written_in_part < chunk_size {
            let remaining = (chunk_size - written_in_part) as usize;
            let to_read = remaining.min(buf.len());
            let n = reader.read(&mut buf[..to_read])?;
            if n == 0 {
                break;
            }
            if part_writer.is_none() {
                part_idx += 1;
                if part_idx > 999 {
                    return Err(RustyRarError::InvalidInput(
                        "archive exceeds 999 split volumes; choose a larger split size".to_owned(),
                    ));
                }
                let part_path = parent.join(format!("{base_name}.{part_idx:03}"));
                if first_part_path.is_none() {
                    first_part_path = Some(part_path.clone());
                }
                part_writer = Some(BufWriter::with_capacity(
                    1024 * 1024,
                    File::create(&part_path)?,
                ));
            }
            if let Some(w) = part_writer.as_mut() {
                w.write_all(&buf[..n])?;
            }
            written_in_part += n as u64;
        }

        if let Some(mut w) = part_writer {
            w.flush()?;
        }

        if written_in_part < chunk_size {
            break;
        }
    }

    let first = first_part_path.ok_or_else(|| {
        RustyRarError::InvalidInput("cannot split an empty archive file".to_owned())
    })?;

    Ok((first, part_idx))
}

/// Permanently join a split archive (`.001`, `.002`, ...) into a single archive file.
pub fn join_split_archive(part_path: &Path, output_path: &Path) -> Result<(PathBuf, usize), RustyRarError> {
    let Some((_base, parts)) = find_split_parts(part_path) else {
        return Err(RustyRarError::InvalidInput(
            "selected file is not part of a .001 split archive".to_owned(),
        ));
    };
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = BufWriter::with_capacity(1024 * 1024, File::create(output_path)?);
    for part in &parts {
        let mut r = BufReader::with_capacity(1024 * 1024, File::open(part)?);
        io::copy(&mut r, &mut out)?;
    }
    out.flush()?;
    Ok((output_path.to_path_buf(), parts.len()))
}
