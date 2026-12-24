use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom};
use std::path::Path;
use zip::{ZipArchive, ZipWriter};

use crate::detect::{detect_format, is_split_part_path};
use crate::model::{ArchiveCommentInfo, ArchiveFormat};
use crate::split::resolve_archive_path;
use crate::RustyRarError;

/// Read embedded archive comment from `.zip` (UTF-8) or `.rar` (RAR5/RAR4 stored CMT blocks).
pub fn get_archive_comment(
    archive_path: &Path,
    _password: Option<&str>,
) -> Result<ArchiveCommentInfo, RustyRarError> {
    let split = is_split_part_path(archive_path);
    let resolved = resolve_archive_path(archive_path)?;
    let eff_path = resolved.path();
    let format = detect_format(eff_path)?;

    match format {
        ArchiveFormat::Zip => {
            let archive = ZipArchive::new(BufReader::new(File::open(eff_path)?))?;
            let raw = archive.comment();
            let comment = if raw.is_empty() {
                None
            } else {
                Some(String::from_utf8_lossy(raw).into_owned())
            };
            Ok(ArchiveCommentInfo {
                comment,
                editable: !split,
                format,
            })
        }
        ArchiveFormat::Rar => {
            let comment = read_rar_comment_best_effort(eff_path);
            Ok(ArchiveCommentInfo {
                comment,
                editable: false,
                format,
            })
        }
        other => Ok(ArchiveCommentInfo {
            comment: None,
            editable: false,
            format: other,
        }),
    }
}

/// Atomically set or clear the embedded comment on a `.zip` archive without recompressing entries.
pub fn set_archive_comment(
    archive_path: &Path,
    comment: &str,
) -> Result<ArchiveCommentInfo, RustyRarError> {
    if is_split_part_path(archive_path) {
        return Err(RustyRarError::InvalidInput(
            "cannot edit comments on a split archive; join volumes first".to_owned(),
        ));
    }
    let format = detect_format(archive_path)?;
    if format != ArchiveFormat::Zip {
        return Err(RustyRarError::UnsupportedFormat(format!(
            "editing archive comments is only supported for ZIP archives (got {})",
            format.label()
        )));
    }

    let parent = archive_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = tempfile::Builder::new()
        .prefix(".rustrar-cmt-")
        .suffix(".zip")
        .tempfile_in(parent)?;

    {
        let mut src = ZipArchive::new(BufReader::new(File::open(archive_path)?))?;
        let mut writer = ZipWriter::new(BufWriter::new(File::create(temp.path())?));
        writer.set_comment(comment)?;

        for i in 0..src.len() {
            let entry = src.by_index_raw(i)?;
            writer.raw_copy_file(entry)?;
        }
        writer.finish()?;
    }

    let temp_path = temp.into_temp_path();
    fs::rename(&temp_path, archive_path).or_else(|_| {
        fs::copy(&temp_path, archive_path)?;
        let _ = fs::remove_file(&temp_path);
        Ok::<(), std::io::Error>(())
    })?;

    Ok(ArchiveCommentInfo {
        comment: if comment.is_empty() {
            None
        } else {
            Some(comment.to_owned())
        },
        editable: true,
        format: ArchiveFormat::Zip,
    })
}

/// Best-effort reader for uncompressed/stored RAR5 (`HEAD_SERVICE` `"CMT"`) and RAR4 (`0x75`) comments.
fn read_rar_comment_best_effort(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let mut sig = [0u8; 8];
    f.read_exact(&mut sig).ok()?;

    if &sig == b"Rar!\x1A\x07\x01\x00" {
        return read_rar5_comment(&mut f);
    }
    if &sig[0..7] == b"Rar!\x1A\x07\x00" {
        let _ = f.seek(SeekFrom::Start(7));
        return read_rar4_comment(&mut f);
    }
    None
}

fn read_vint(buf: &[u8], pos: &mut usize) -> Option<u64> {
    let mut val = 0u64;
    let mut shift = 0u32;
    for _ in 0..10 {
        let b = *buf.get(*pos)?;
        *pos += 1;
        val |= u64::from(b & 0x7F) << shift;
        if (b & 0x80) == 0 {
            return Some(val);
        }
        shift += 7;
    }
    None
}

fn read_rar5_comment(f: &mut File) -> Option<String> {
    // Walk RAR5 headers looking for HEAD_SERVICE (type == 3) named "CMT" with method 0 (stored).
    for _ in 0..256 {
        let mut crc = [0u8; 4];
        if f.read_exact(&mut crc).is_err() {
            break;
        }
        // Read header size vint (up to 4 bytes)
        let mut hdr_size = 0u64;
        let mut shift = 0u32;
        loop {
            let mut b = [0u8; 1];
            f.read_exact(&mut b).ok()?;
            hdr_size |= u64::from(b[0] & 0x7F) << shift;
            if (b[0] & 0x80) == 0 {
                break;
            }
            shift += 7;
            if shift > 28 {
                return None;
            }
        }
        if hdr_size == 0 || hdr_size > 2 * 1024 * 1024 {
            break;
        }
        let mut hdr = vec![0u8; hdr_size as usize];
        f.read_exact(&mut hdr).ok()?;
        let mut p = 0usize;
        let htype = read_vint(&hdr, &mut p)?;
        let hflags = read_vint(&hdr, &mut p)?;
        let _extra_size = if (hflags & 0x0001) != 0 {
            read_vint(&hdr, &mut p)?
        } else {
            0
        };
        let data_size = if (hflags & 0x0002) != 0 {
            read_vint(&hdr, &mut p)?
        } else {
            0
        };

        // End of archive header (type == 5)
        if htype == 5 {
            break;
        }

        // Service header (type == 3)
        if htype == 3 && data_size > 0 && data_size <= 256 * 1024 {
            let file_flags = read_vint(&hdr, &mut p)?;
            let _unpacked_size = read_vint(&hdr, &mut p)?;
            let _attrs = read_vint(&hdr, &mut p)?;
            if (file_flags & 0x0002) != 0 {
                p = p.checked_add(4)?;
            }
            if (file_flags & 0x0004) != 0 {
                p = p.checked_add(4)?;
            }
            let comp_info = read_vint(&hdr, &mut p)?;
            let method = (comp_info >> 7) & 0x07;
            let _host_os = read_vint(&hdr, &mut p)?;
            let name_len = read_vint(&hdr, &mut p)? as usize;
            let name = hdr.get(p..p + name_len)?;
            if name == b"CMT" && method == 0 {
                let mut data = vec![0u8; data_size as usize];
                f.read_exact(&mut data).ok()?;
                let text = String::from_utf8_lossy(&data).trim_end_matches('\0').to_owned();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }

        if data_size > 0 {
            f.seek(SeekFrom::Current(data_size as i64)).ok()?;
        }
    }
    None
}

fn read_rar4_comment(f: &mut File) -> Option<String> {
    for _ in 0..256 {
        let mut base = [0u8; 7];
        if f.read_exact(&mut base).is_err() {
            break;
        }
        let htype = base[2];
        let hflags = u16::from_le_bytes([base[3], base[4]]);
        let hsize = u16::from_le_bytes([base[5], base[6]]) as usize;
        if hsize < 7 {
            break;
        }
        let mut add_size = 0u32;
        let rest_len = hsize - 7;
        let mut rest = vec![0u8; rest_len];
        if rest_len > 0 {
            f.read_exact(&mut rest).ok()?;
        }
        if (hflags & 0x8000) != 0 && rest.len() >= 4 {
            add_size = u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]);
        }

        // RAR4 old-style comment header (0x75) with method 0x30 (stored)
        if htype == 0x75 && rest.len() >= 6 {
            let method = rest[3];
            if method == 0x30 && rest.len() > 6 {
                let text = String::from_utf8_lossy(&rest[6..]).into_owned();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
        // RAR4 new-style subblock (0x7A) named "CMT" with method 0x30 (stored)
        if htype == 0x7A && rest.len() >= 25 && add_size > 0 && add_size <= 256 * 1024 {
            let method = rest[18];
            let name_len = u16::from_le_bytes([rest[19], rest[20]]) as usize;
            if 25 + name_len <= rest.len() && &rest[25..25 + name_len] == b"CMT" && method == 0x30 {
                let mut data = vec![0u8; add_size as usize];
                f.read_exact(&mut data).ok()?;
                let text = String::from_utf8_lossy(&data).trim_end_matches('\0').to_owned();
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }

        if htype == 0x7B {
            break;
        }
        if add_size > 0 {
            f.seek(SeekFrom::Current(i64::from(add_size))).ok()?;
        }
    }
    None
}
