pub mod benchmark;
pub mod comment;
pub mod detect;
pub mod diff;
pub mod edit;
pub mod formats;
pub mod hash;
pub mod model;
pub mod ops;
pub mod preview;
pub mod progress;
pub mod security;
pub mod split;
#[cfg(all(target_os = "windows", target_arch = "x86"))]
mod unrar_x86_shim;

use thiserror::Error;

pub use benchmark::benchmark_compression;
pub use comment::{get_archive_comment, set_archive_comment};
pub use detect::{archive_folder_stem, detect_by_extension, detect_format, is_split_part_path};
pub use diff::diff_archives;
pub use edit::edit_archive;
pub use hash::hash_archive_entry;
pub use model::{
    ArchiveCommentInfo, ArchiveDiffReport, ArchiveEntry, ArchiveFormat, ArchiveListing,
    BenchmarkEntry, BenchmarkReport, CompressionLevel, CompressionMethodChoice, ConvertOptions,
    CreateOptions, DiffEntry, DiffStatus, EditArchiveOptions, EntryHashes, ExtractOptions,
    ExtractTarget, OperationSummary, PreviewContent, TestSummary,
};
pub use ops::{
    convert_archive, create_archive, extract_archive, list_archive, preview_entry,
    resolve_extract_destination, test_archive,
};
pub use progress::{CancelToken, ProgressEvent, ProgressTracker};
pub use security::{normalize_archive_entry_path, sanitize_extract_path};
pub use split::{find_split_parts, join_split_archive, resolve_archive_path};

#[derive(Debug, Error)]
pub enum RustyRarError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),

    #[error("7z archive error: {0}")]
    SevenZ(String),

    #[error("RAR archive error: {0}")]
    Rar(String),

    #[error("unsupported archive format: {0}")]
    UnsupportedFormat(String),

    #[error("unsafe path blocked (Zip-Slip protection) for entry '{entry}': {reason}")]
    UnsafePath { entry: String, reason: String },

    #[error("password required to open or extract this archive")]
    PasswordRequired,

    #[error("incorrect password for encrypted archive")]
    InvalidPassword,

    #[error("entry not found inside archive: {0}")]
    EntryNotFound(String),

    #[error("destination file already exists: {0}")]
    AlreadyExists(String),

    #[error("invalid input: {0}")]
    InvalidInput(String),

    #[error("operation cancelled by user")]
    Cancelled,

    #[error("{0}")]
    Other(String),
}
