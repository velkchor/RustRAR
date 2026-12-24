use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use crate::{ArchiveFormat, RustyRarError};

/// Detect archive format from magic bytes first, falling back to extension when needed.
/// Distinguishes `.tar.*` compound archives vs single-stream `.gz`, `.bz2`, `.xz`, `.zst`,
/// and detects read-only ISO-9660 disc images.
pub fn detect_format(path: &Path) -> Result<ArchiveFormat, RustyRarError> {
    if path.exists() {
        if let Ok(Some(fmt)) = detect_by_magic(path) {
            return Ok(fmt);
        }
    }
    detect_by_extension(path)
}

/// Strip trailing numeric split volume extension like `.001`, `.002`, etc.
pub fn strip_split_suffix(name: &str) -> Option<&str> {
    let dot = name.rfind('.')?;
    let ext = &name[dot + 1..];
    if ext.len() == 3 && ext.bytes().all(|b| b.is_ascii_digit()) && ext != "000" {
        Some(&name[..dot])
    } else {
        None
    }
}

pub fn is_split_part_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .and_then(strip_split_suffix)
        .is_some()
}

pub fn detect_by_extension(path: &Path) -> Result<ArchiveFormat, RustyRarError> {
    let raw_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    let effective = strip_split_suffix(raw_name).unwrap_or(raw_name);
    let name = effective.to_ascii_lowercase();

    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        return Ok(ArchiveFormat::TarGz);
    }
    if name.ends_with(".tar.bz2") || name.ends_with(".tbz2") || name.ends_with(".tbz") {
        return Ok(ArchiveFormat::TarBz2);
    }
    if name.ends_with(".tar.xz") || name.ends_with(".txz") {
        return Ok(ArchiveFormat::TarXz);
    }
    if name.ends_with(".tar.zst") || name.ends_with(".tzst") {
        return Ok(ArchiveFormat::TarZst);
    }

    let ext = effective
        .rfind('.')
        .map(|i| effective[i + 1..].to_ascii_lowercase());

    match ext.as_deref() {
        Some("zip") => Ok(ArchiveFormat::Zip),
        Some("7z") => Ok(ArchiveFormat::SevenZ),
        Some("rar") => Ok(ArchiveFormat::Rar),
        Some("tar") => Ok(ArchiveFormat::Tar),
        Some("gz") => Ok(ArchiveFormat::Gz),
        Some("bz2") => Ok(ArchiveFormat::Bz2),
        Some("xz") => Ok(ArchiveFormat::Xz),
        Some("zst") | Some("zstd") => Ok(ArchiveFormat::Zst),
        Some("iso") => Ok(ArchiveFormat::Iso),
        _ => Err(RustyRarError::UnsupportedFormat(
            path.display().to_string(),
        )),
    }
}

fn detect_by_magic(path: &Path) -> Result<Option<ArchiveFormat>, RustyRarError> {
    let mut f = File::open(path)?;
    let mut head = [0u8; 512];
    let n = f.read(&mut head)?;
    let buf = &head[..n];

    let lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();

    // ZIP: PK\x03\x04, PK\x05\x06 (empty), PK\x07\x08 (spanned)
    if buf.len() >= 4
        && (buf.starts_with(b"PK\x03\x04")
            || buf.starts_with(b"PK\x05\x06")
            || buf.starts_with(b"PK\x07\x08"))
    {
        return Ok(Some(ArchiveFormat::Zip));
    }

    // 7z: 37 7A BC AF 27 1C
    if buf.starts_with(&[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C]) {
        return Ok(Some(ArchiveFormat::SevenZ));
    }

    // RAR4 (Rar!\x1A\x07\x00) or RAR5 (Rar!\x1A\x07\x01\x00)
    if buf.starts_with(b"Rar!\x1A\x07\x00") || buf.starts_with(b"Rar!\x1A\x07\x01\x00") {
        return Ok(Some(ArchiveFormat::Rar));
    }

    // GZIP: 1F 8B -> check extension or inner tar header
    if buf.starts_with(&[0x1F, 0x8B]) {
        if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") || gzip_holds_tar(path) {
            return Ok(Some(ArchiveFormat::TarGz));
        }
        return Ok(Some(ArchiveFormat::Gz));
    }

    // BZIP2: "BZh" + blocksize '1'..'9'
    if buf.len() >= 4 && &buf[0..3] == b"BZh" && (b'1'..=b'9').contains(&buf[3]) {
        if lower.ends_with(".tar.bz2")
            || lower.ends_with(".tbz2")
            || lower.ends_with(".tbz")
            || bzip2_holds_tar(path)
        {
            return Ok(Some(ArchiveFormat::TarBz2));
        }
        return Ok(Some(ArchiveFormat::Bz2));
    }

    // XZ: FD 37 7A 58 5A 00
    if buf.starts_with(&[0xFD, 0x37, 0x7A, 0x58, 0x5A, 0x00]) {
        if lower.ends_with(".tar.xz") || lower.ends_with(".txz") || xz_holds_tar(path) {
            return Ok(Some(ArchiveFormat::TarXz));
        }
        return Ok(Some(ArchiveFormat::Xz));
    }

    // ZSTD: 28 B5 2F FD -> check extension or inner tar header
    if buf.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]) {
        if lower.ends_with(".tar.zst") || lower.ends_with(".tzst") || zstd_holds_tar(path) {
            return Ok(Some(ArchiveFormat::TarZst));
        }
        return Ok(Some(ArchiveFormat::Zst));
    }

    // TAR: "ustar" at offset 257
    if buf.len() >= 263 && &buf[257..262] == b"ustar" {
        return Ok(Some(ArchiveFormat::Tar));
    }

    // ISO-9660: "CD001" at offset 0x8001, 0x8801, or 0x9001
    for offset in [0x8001u64, 0x8801u64, 0x9001u64] {
        if f.seek(SeekFrom::Start(offset)).is_ok() {
            let mut sig = [0u8; 5];
            if f.read_exact(&mut sig).is_ok() && &sig == b"CD001" {
                return Ok(Some(ArchiveFormat::Iso));
            }
        }
    }

    Ok(None)
}

fn gzip_holds_tar(path: &Path) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    let mut decoder = flate2::read::GzDecoder::new(f);
    let mut inner = [0u8; 265];
    read_exact_prefix(&mut decoder, &mut inner) && &inner[257..262] == b"ustar"
}

fn bzip2_holds_tar(path: &Path) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    let mut decoder = bzip2::read::BzDecoder::new(f);
    let mut inner = [0u8; 265];
    read_exact_prefix(&mut decoder, &mut inner) && &inner[257..262] == b"ustar"
}

fn xz_holds_tar(path: &Path) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    let mut decoder = lzma_rust2::XzReader::new(f, true);
    let mut inner = [0u8; 265];
    read_exact_prefix(&mut decoder, &mut inner) && &inner[257..262] == b"ustar"
}

fn zstd_holds_tar(path: &Path) -> bool {
    let Ok(f) = File::open(path) else {
        return false;
    };
    let Ok(mut decoder) = zstd::stream::read::Decoder::new(f) else {
        return false;
    };
    let mut inner = [0u8; 265];
    read_exact_prefix(&mut decoder, &mut inner) && &inner[257..262] == b"ustar"
}

fn read_exact_prefix<R: Read>(reader: &mut R, buf: &mut [u8]) -> bool {
    let mut filled = 0;
    while filled < buf.len() {
        match reader.read(&mut buf[filled..]) {
            Ok(0) => return false,
            Ok(n) => filled += n,
            Err(_) => return false,
        }
    }
    true
}

/// Strip archive compound extensions (and optional `.001` split suffix) for "Extract to [Folder Name]" mode.
pub fn archive_folder_stem(path: &Path) -> String {
    let raw_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("archive");
    let name = strip_split_suffix(raw_name).unwrap_or(raw_name);
    let lower = name.to_ascii_lowercase();
    for suffix in [
        ".tar.gz",
        ".tar.bz2",
        ".tar.xz",
        ".tar.zst",
        ".tgz",
        ".tbz2",
        ".tbz",
        ".txz",
        ".tzst",
        ".zip",
        ".7z",
        ".rar",
        ".tar",
        ".gz",
        ".bz2",
        ".xz",
        ".zst",
        ".iso",
    ] {
        if lower.ends_with(suffix) && name.len() > suffix.len() {
            return name[..name.len() - suffix.len()].to_owned();
        }
    }
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("archive")
        .to_owned()
}
