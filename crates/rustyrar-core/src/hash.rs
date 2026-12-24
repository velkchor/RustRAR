use bzip2::read::BzDecoder;
use flate2::read::GzDecoder;
use lzma_rust2::XzReader;
use md5::{Digest as Md5Digest, Md5};
use sevenz_rust::{Password, SevenZReader};
use sha2::Sha256;
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use tar::Archive;
use zip::ZipArchive;

use crate::detect::detect_format;
use crate::formats::iso_fmt;
use crate::model::{ArchiveFormat, EntryHashes};
use crate::security::normalize_archive_entry_path;
use crate::split::resolve_archive_path;
use crate::RustyRarError;

struct MultiHasher {
    crc: crc32fast::Hasher,
    md5: Md5,
    sha256: Sha256,
    blake3: blake3::Hasher,
    size: u64,
}

impl MultiHasher {
    fn new() -> Self {
        Self {
            crc: crc32fast::Hasher::new(),
            md5: Md5::new(),
            sha256: Sha256::new(),
            blake3: blake3::Hasher::new(),
            size: 0,
        }
    }

    fn update_from_reader<R: Read + ?Sized>(&mut self, reader: &mut R) -> Result<(), RustyRarError> {
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            let chunk = &buf[..n];
            self.crc.update(chunk);
            self.md5.update(chunk);
            self.sha256.update(chunk);
            self.blake3.update(chunk);
            self.size = self.size.saturating_add(n as u64);
        }
        Ok(())
    }

    fn finish(self, entry_path: String) -> EntryHashes {
        let crc_val = self.crc.finalize();
        let md5_hex = hex_lower(&self.md5.finalize());
        let sha256_hex = hex_lower(&self.sha256.finalize());
        let blake3_hex = self.blake3.finalize().to_hex().to_string();
        EntryHashes {
            entry_path,
            size: self.size,
            crc32: format!("{crc_val:08x}"),
            md5: md5_hex,
            sha256: sha256_hex,
            blake3: blake3_hex,
        }
    }
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Stream a single archive entry in one pass and compute CRC32, MD5, SHA-256, and BLAKE3.
pub fn hash_archive_entry(
    archive_path: &Path,
    entry_path: &str,
    password: Option<&str>,
) -> Result<EntryHashes, RustyRarError> {
    let resolved = resolve_archive_path(archive_path)?;
    let path = resolved.path();
    let format = detect_format(path)?;
    let target_norm = normalize_archive_entry_path(entry_path)?;
    let pw = password.filter(|s| !s.is_empty());

    match format {
        ArchiveFormat::Zip => hash_zip_entry(path, &target_norm, pw),
        ArchiveFormat::SevenZ => hash_7z_entry(path, &target_norm, pw),
        ArchiveFormat::Rar => hash_rar_entry(path, &target_norm, pw),
        ArchiveFormat::Tar => hash_tar_reader(BufReader::new(File::open(path)?), &target_norm),
        ArchiveFormat::TarGz => {
            hash_tar_reader(GzDecoder::new(BufReader::new(File::open(path)?)), &target_norm)
        }
        ArchiveFormat::TarBz2 => {
            hash_tar_reader(BzDecoder::new(BufReader::new(File::open(path)?)), &target_norm)
        }
        ArchiveFormat::TarXz => hash_tar_reader(
            XzReader::new(BufReader::new(File::open(path)?), true),
            &target_norm,
        ),
        ArchiveFormat::TarZst => {
            let dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(path)?))?;
            hash_tar_reader(dec, &target_norm)
        }
        ArchiveFormat::Gz => {
            let mut dec = GzDecoder::new(BufReader::new(File::open(path)?));
            let mut hasher = MultiHasher::new();
            hasher.update_from_reader(&mut dec)?;
            Ok(hasher.finish(target_norm))
        }
        ArchiveFormat::Bz2 => {
            let mut dec = BzDecoder::new(BufReader::new(File::open(path)?));
            let mut hasher = MultiHasher::new();
            hasher.update_from_reader(&mut dec)?;
            Ok(hasher.finish(target_norm))
        }
        ArchiveFormat::Xz => {
            let mut dec = XzReader::new(BufReader::new(File::open(path)?), true);
            let mut hasher = MultiHasher::new();
            hasher.update_from_reader(&mut dec)?;
            Ok(hasher.finish(target_norm))
        }
        ArchiveFormat::Zst => {
            let mut dec = zstd::stream::read::Decoder::new(BufReader::new(File::open(path)?))?;
            let mut hasher = MultiHasher::new();
            hasher.update_from_reader(&mut dec)?;
            Ok(hasher.finish(target_norm))
        }
        ArchiveFormat::Iso => {
            let (offset, size) = iso_fmt::locate_iso_entry(path, &target_norm)?;
            let mut f = File::open(path)?;
            f.seek(SeekFrom::Start(offset))?;
            let mut slice = f.take(size);
            let mut hasher = MultiHasher::new();
            hasher.update_from_reader(&mut slice)?;
            Ok(hasher.finish(target_norm))
        }
    }
}

fn hash_zip_entry(
    path: &Path,
    target_norm: &str,
    password: Option<&str>,
) -> Result<EntryHashes, RustyRarError> {
    let mut archive = ZipArchive::new(BufReader::new(File::open(path)?))?;
    for i in 0..archive.len() {
        let matches = matches!(
            archive.name_for_index(i),
            Some(Ok(n)) if normalize_archive_entry_path(n.as_ref()).is_ok_and(|norm| norm == target_norm)
        );
        if !matches {
            continue;
        }
        let mut entry = if let Some(pw) = password {
            archive.by_index_decrypt(i, pw.as_bytes()).map_err(|e| match e {
                zip::result::ZipError::InvalidPassword => RustyRarError::InvalidPassword,
                other => other.into(),
            })?
        } else {
            match archive.by_index(i) {
                Ok(e) => e,
                Err(zip::result::ZipError::UnsupportedArchive(_)) => {
                    return Err(RustyRarError::PasswordRequired);
                }
                Err(e) => return Err(e.into()),
            }
        };
        if entry.is_dir() {
            return Err(RustyRarError::InvalidInput("cannot hash a directory entry".to_owned()));
        }
        let mut hasher = MultiHasher::new();
        hasher.update_from_reader(&mut entry)?;
        return Ok(hasher.finish(target_norm.to_owned()));
    }
    Err(RustyRarError::EntryNotFound(target_norm.to_owned()))
}

fn hash_7z_entry(
    path: &Path,
    target_norm: &str,
    password: Option<&str>,
) -> Result<EntryHashes, RustyRarError> {
    let pw = password.map(Password::from).unwrap_or_else(Password::empty);
    let mut reader = SevenZReader::open(path, pw).map_err(|e| {
        let lower = e.to_string().to_ascii_lowercase();
        if lower.contains("password") {
            if password.is_some() {
                RustyRarError::InvalidPassword
            } else {
                RustyRarError::PasswordRequired
            }
        } else {
            RustyRarError::SevenZ(e.to_string())
        }
    })?;
    let mut result: Option<EntryHashes> = None;
    reader
        .for_each_entries(|entry, r| {
            if let Ok(norm) = normalize_archive_entry_path(entry.name()) {
                if norm == target_norm && !entry.is_directory() {
                    let mut hasher = MultiHasher::new();
                    hasher
                        .update_from_reader(r)
                        .map_err(|e| sevenz_rust::Error::other(e.to_string()))?;
                    result = Some(hasher.finish(norm));
                    return Ok(false);
                }
            }
            if !entry.is_directory() {
                io::copy(r, &mut io::sink())?;
            }
            Ok(true)
        })
        .map_err(|e| RustyRarError::SevenZ(e.to_string()))?;
    result.ok_or_else(|| RustyRarError::EntryNotFound(target_norm.to_owned()))
}

fn hash_rar_entry(
    path: &Path,
    target_norm: &str,
    password: Option<&str>,
) -> Result<EntryHashes, RustyRarError> {
    let mut archive = match password {
        Some(pw) => unrar::Archive::with_password(path, pw)
            .open_for_processing()
            .map_err(|e| RustyRarError::Rar(e.to_string()))?,
        None => unrar::Archive::new(path)
            .open_for_processing()
            .map_err(|e| RustyRarError::Rar(e.to_string()))?,
    };
    while let Some(header) = archive
        .read_header()
        .map_err(|e| RustyRarError::Rar(e.to_string()))?
    {
        let raw_name = header.entry().filename.to_string_lossy().into_owned();
        let is_dir = header.entry().is_directory();
        if !is_dir
            && normalize_archive_entry_path(&raw_name)
                .is_ok_and(|norm| norm == target_norm)
        {
            let (data, _next) = header.read().map_err(|e| {
                let msg = e.to_string().to_ascii_lowercase();
                if msg.contains("password") || msg.contains("bad data") {
                    if password.is_some() {
                        RustyRarError::InvalidPassword
                    } else {
                        RustyRarError::PasswordRequired
                    }
                } else {
                    RustyRarError::Rar(e.to_string())
                }
            })?;
            let mut hasher = MultiHasher::new();
            let mut cursor = io::Cursor::new(data);
            hasher.update_from_reader(&mut cursor)?;
            return Ok(hasher.finish(target_norm.to_owned()));
        }
        archive = header
            .skip()
            .map_err(|e| RustyRarError::Rar(e.to_string()))?;
    }
    Err(RustyRarError::EntryNotFound(target_norm.to_owned()))
}

fn hash_tar_reader<R: Read>(reader: R, target_norm: &str) -> Result<EntryHashes, RustyRarError> {
    let mut archive = Archive::new(reader);
    for entry_res in archive.entries()? {
        let mut entry = entry_res?;
        let raw_path = entry.path()?.to_string_lossy().into_owned();
        if let Ok(norm) = normalize_archive_entry_path(&raw_path) {
            if norm == target_norm && !entry.header().entry_type().is_dir() {
                let mut hasher = MultiHasher::new();
                hasher.update_from_reader(&mut entry)?;
                return Ok(hasher.finish(norm));
            }
        }
    }
    Err(RustyRarError::EntryNotFound(target_norm.to_owned()))
}
