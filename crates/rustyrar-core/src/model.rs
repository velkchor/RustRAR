use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Supported archive and single-stream compression formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFormat {
    Zip,
    SevenZ,
    Rar,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    Gz,
    Bz2,
    Xz,
    Zst,
    Iso,
}

impl ArchiveFormat {
    /// Human-readable short label for UI and CLI output.
    pub fn label(self) -> &'static str {
        match self {
            Self::Zip => "ZIP",
            Self::SevenZ => "7Z",
            Self::Rar => "RAR",
            Self::Tar => "TAR",
            Self::TarGz => "TAR.GZ",
            Self::TarBz2 => "TAR.BZ2",
            Self::TarXz => "TAR.XZ",
            Self::TarZst => "TAR.ZST",
            Self::Gz => "GZ",
            Self::Bz2 => "BZ2",
            Self::Xz => "XZ",
            Self::Zst => "ZST",
            Self::Iso => "ISO",
        }
    }

    /// Standard file extension without leading dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => "zip",
            Self::SevenZ => "7z",
            Self::Rar => "rar",
            Self::Tar => "tar",
            Self::TarGz => "tar.gz",
            Self::TarBz2 => "tar.bz2",
            Self::TarXz => "tar.xz",
            Self::TarZst => "tar.zst",
            Self::Gz => "gz",
            Self::Bz2 => "bz2",
            Self::Xz => "xz",
            Self::Zst => "zst",
            Self::Iso => "iso",
        }
    }

    /// Whether this format supports creating new archives in RustRAR.
    pub fn supports_create(self) -> bool {
        matches!(
            self,
            Self::Zip
                | Self::SevenZ
                | Self::Tar
                | Self::TarGz
                | Self::TarBz2
                | Self::TarXz
                | Self::TarZst
                | Self::Zst
                | Self::Gz
                | Self::Bz2
                | Self::Xz
        )
    }

    /// Whether this format supports AES-256 password encryption on creation.
    pub fn supports_encryption(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZ)
    }
}

/// User-selectable compression algorithm across supported formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionMethodChoice {
    #[default]
    Auto,
    Store,
    Deflate,
    Bzip2,
    Lzma,
    Lzma2,
    Zstd,
}

impl CompressionMethodChoice {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Store => "Store",
            Self::Deflate => "Deflate",
            Self::Bzip2 => "Bzip2",
            Self::Lzma => "LZMA",
            Self::Lzma2 => "LZMA2",
            Self::Zstd => "Zstd",
        }
    }
}

/// User-selectable compression levels across supported encoders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionLevel {
    Store,
    Fast,
    #[default]
    Normal,
    Maximum,
    Ultra,
}

impl CompressionLevel {
    /// Map level to deflate/gzip numeric level (0..=9).
    pub fn gzip_level(self) -> u32 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Normal => 6,
            Self::Maximum => 8,
            Self::Ultra => 9,
        }
    }

    /// Map level to zip deflate numeric level (0..=9).
    pub fn zip_level(self) -> i64 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Normal => 6,
            Self::Maximum => 8,
            Self::Ultra => 9,
        }
    }

    /// Map level to Zstandard compression level (1..=22).
    pub fn zstd_level(self) -> i32 {
        match self {
            Self::Store => 1,
            Self::Fast => 3,
            Self::Normal => 7,
            Self::Maximum => 17,
            Self::Ultra => 22,
        }
    }

    /// Map level to LZMA2 preset level (0..=9) for 7z.
    pub fn sevenz_level(self) -> u32 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Normal => 5,
            Self::Maximum => 7,
            Self::Ultra => 9,
        }
    }

    /// Map level to Bzip2 compression level (1..=9).
    pub fn bzip2_level(self) -> u32 {
        match self {
            Self::Store | Self::Fast => 1,
            Self::Normal => 6,
            Self::Maximum => 8,
            Self::Ultra => 9,
        }
    }

    /// Map level to XZ preset (0..=9).
    pub fn xz_preset(self) -> u32 {
        match self {
            Self::Store => 0,
            Self::Fast => 1,
            Self::Normal => 5,
            Self::Maximum => 7,
            Self::Ultra => 9,
        }
    }
}

/// Extraction target mode matching WinRAR / Explorer ergonomics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "path", rename_all = "snake_case")]
pub enum ExtractTarget {
    /// Extract directly into the archive's parent directory.
    Here,
    /// Extract into a subfolder named after the archive stem.
    ToFolder,
    /// Smart extract: extract directly if the archive has a single root folder,
    /// otherwise extract into a subfolder named after the archive stem.
    Smart,
    /// Extract into a caller-specified directory.
    Custom(PathBuf),
}

/// Single entry inside an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveEntry {
    /// Normalized forward-slash path inside the archive (e.g. "src/main.rs").
    pub path: String,
    /// File or folder display name (last path segment).
    pub name: String,
    /// Parent directory inside the archive (empty string for root).
    pub parent: String,
    pub is_dir: bool,
    pub size: u64,
    pub compressed_size: Option<u64>,
    /// Savings ratio percentage (0.0..=100.0) when packed size is known.
    pub ratio: Option<f64>,
    /// ISO-8601 UTC timestamp if present in archive metadata.
    pub modified: Option<String>,
    pub encrypted: bool,
    pub method: Option<String>,
    pub crc32: Option<u32>,
}

/// Archive summary returned when opening/listing an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveListing {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub format_label: String,
    pub archive_size: u64,
    pub total_uncompressed: u64,
    pub total_compressed: u64,
    pub entry_count: usize,
    pub folder_count: usize,
    pub has_encrypted_entries: bool,
    pub entries: Vec<ArchiveEntry>,
}

/// Options for creating a new archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOptions {
    pub inputs: Vec<PathBuf>,
    pub output_path: PathBuf,
    pub format: ArchiveFormat,
    pub level: CompressionLevel,
    #[serde(default)]
    pub method: CompressionMethodChoice,
    pub password: Option<String>,
    /// Number of worker threads (0 = automatic via rayon/num_cpus).
    pub threads: usize,
    /// Optional split volume size in bytes (produces `.001`, `.002`, ...).
    #[serde(default)]
    pub split_size_bytes: Option<u64>,
    /// Solid compression mode for 7z archives.
    #[serde(default)]
    pub solid: bool,
}

/// Options for converting an existing archive into another format/method.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConvertOptions {
    pub source_path: PathBuf,
    pub output_path: PathBuf,
    pub target_format: ArchiveFormat,
    pub level: CompressionLevel,
    #[serde(default)]
    pub method: CompressionMethodChoice,
    pub source_password: Option<String>,
    pub target_password: Option<String>,
    #[serde(default)]
    pub threads: usize,
    #[serde(default)]
    pub split_size_bytes: Option<u64>,
    #[serde(default)]
    pub solid: bool,
}

/// Options for editing an existing `.zip` or `.7z` archive in-place (add/delete/rename).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditArchiveOptions {
    pub archive_path: PathBuf,
    pub password: Option<String>,
    #[serde(default)]
    pub add_files: Vec<PathBuf>,
    #[serde(default)]
    pub target_subpath: String,
    #[serde(default)]
    pub delete_entries: Vec<String>,
    #[serde(default)]
    pub renames: Vec<(String, String)>,
    #[serde(default)]
    pub level: CompressionLevel,
    #[serde(default)]
    pub method: CompressionMethodChoice,
}

/// Cryptographic hashes for a single archive entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryHashes {
    pub entry_path: String,
    pub size: u64,
    pub crc32: String,
    pub md5: String,
    pub sha256: String,
    pub blake3: String,
}

/// Options for extracting an archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractOptions {
    pub archive_path: PathBuf,
    pub target: ExtractTarget,
    pub password: Option<String>,
    /// Optional subset of normalized archive entry paths; empty means extract all.
    pub selected_entries: Vec<String>,
    pub overwrite: bool,
}

/// Result summary after an extraction or creation operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationSummary {
    pub output_path: PathBuf,
    pub format: ArchiveFormat,
    pub files_processed: u64,
    pub bytes_processed: u64,
    pub elapsed_ms: u64,
    pub average_speed_mb_s: f64,
    #[serde(default)]
    pub split_parts: Option<usize>,
}

/// Result of archive integrity testing.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSummary {
    pub archive_path: PathBuf,
    pub format: ArchiveFormat,
    pub files_tested: u64,
    pub bytes_verified: u64,
    pub elapsed_ms: u64,
    pub ok: bool,
}

/// In-app preview payload for a single archive entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PreviewContent {
    Text {
        text: String,
        language: String,
        truncated: bool,
        total_size: u64,
    },
    Image {
        mime: String,
        base64_data: String,
        size: u64,
    },
    Pdf {
        base64_data: String,
        size: u64,
    },
    Binary {
        size: u64,
        hex_head: String,
        message: String,
    },
}

/// Embedded archive comment metadata (ZIP read/write, RAR read-only).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveCommentInfo {
    pub comment: Option<String>,
    pub editable: bool,
    pub format: ArchiveFormat,
}

/// Diff status between two archive versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffStatus {
    Added,
    Removed,
    Modified,
    Unchanged,
}

/// Single compared entry between two archives.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffEntry {
    pub path: String,
    pub is_dir: bool,
    pub status: DiffStatus,
    pub left_size: Option<u64>,
    pub right_size: Option<u64>,
    pub left_crc32: Option<u32>,
    pub right_crc32: Option<u32>,
    pub size_delta: i64,
}

/// Full comparison report between two archives.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveDiffReport {
    pub left_path: PathBuf,
    pub right_path: PathBuf,
    pub left_format: ArchiveFormat,
    pub right_format: ArchiveFormat,
    pub added_count: usize,
    pub removed_count: usize,
    pub modified_count: usize,
    pub unchanged_count: usize,
    pub left_total_bytes: u64,
    pub right_total_bytes: u64,
    pub entries: Vec<DiffEntry>,
}

/// Single method row in a quick compression benchmark.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkEntry {
    pub id: String,
    pub label: String,
    pub format: ArchiveFormat,
    pub method: CompressionMethodChoice,
    pub compressed_bytes: u64,
    pub ratio_percent: f64,
    pub elapsed_ms: u64,
    pub speed_mb_s: f64,
    pub is_fastest: bool,
    pub is_smallest: bool,
    pub error: Option<String>,
}

/// Full quick compression benchmark report.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchmarkReport {
    pub original_bytes: u64,
    pub file_count: u64,
    pub results: Vec<BenchmarkEntry>,
}
