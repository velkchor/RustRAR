use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use crate::formats::collect_input_items;
use crate::model::{
    ArchiveFormat, BenchmarkEntry, BenchmarkReport, CompressionLevel, CompressionMethodChoice,
    CreateOptions,
};
use crate::ops::create_archive;
use crate::progress::{CancelToken, ProgressTracker};
use crate::RustyRarError;

/// Benchmark compression speed and output size across key methods on user-selected inputs.
pub fn benchmark_compression(
    inputs: &[PathBuf],
    level: CompressionLevel,
    threads: usize,
    cancel: &CancelToken,
) -> Result<BenchmarkReport, RustyRarError> {
    cancel.check()?;
    let (items, original_bytes) = collect_input_items(inputs)?;
    let file_count = items.iter().filter(|i| !i.is_dir).count() as u64;
    if file_count == 0 {
        return Err(RustyRarError::InvalidInput(
            "selected inputs contain no files to benchmark".to_owned(),
        ));
    }

    let tmp = tempfile::Builder::new().prefix("rustrar-bench-").tempdir()?;

    let profiles: &[(&str, &str, ArchiveFormat, CompressionMethodChoice, &str)] = &[
        (
            "zip_deflate",
            "ZIP · Deflate",
            ArchiveFormat::Zip,
            CompressionMethodChoice::Deflate,
            "bench_deflate.zip",
        ),
        (
            "zip_zstd",
            "ZIP · Zstd",
            ArchiveFormat::Zip,
            CompressionMethodChoice::Zstd,
            "bench_zstd.zip",
        ),
        (
            "zip_bzip2",
            "ZIP · Bzip2",
            ArchiveFormat::Zip,
            CompressionMethodChoice::Bzip2,
            "bench_bzip2.zip",
        ),
        (
            "7z_lzma2",
            "7Z · LZMA2",
            ArchiveFormat::SevenZ,
            CompressionMethodChoice::Lzma2,
            "bench_lzma2.7z",
        ),
        (
            "tar_zst",
            "TAR.ZST · Zstd",
            ArchiveFormat::TarZst,
            CompressionMethodChoice::Zstd,
            "bench.tar.zst",
        ),
        (
            "tar_xz",
            "TAR.XZ · LZMA2",
            ArchiveFormat::TarXz,
            CompressionMethodChoice::Lzma2,
            "bench.tar.xz",
        ),
    ];

    let mut results = Vec::with_capacity(profiles.len());

    for &(id, label, format, method, filename) in profiles {
        cancel.check()?;
        let out_path = tmp.path().join(filename);
        let opts = CreateOptions {
            inputs: inputs.to_vec(),
            output_path: out_path.clone(),
            format,
            level,
            method,
            password: None,
            threads,
            split_size_bytes: None,
            solid: false,
        };
        let tracker = ProgressTracker::noop("benchmark");
        let start = Instant::now();
        match create_archive(&opts, &tracker, cancel) {
            Ok(_) => {
                let elapsed_ms = start.elapsed().as_millis().max(1) as u64;
                let compressed_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
                let ratio_percent = if original_bytes > 0 {
                    let pct = (1.0 - (compressed_bytes as f64 / original_bytes as f64)) * 100.0;
                    (pct * 10.0).round() / 10.0
                } else {
                    0.0
                };
                let speed_mb_s = (original_bytes as f64 / (1024.0 * 1024.0))
                    / (elapsed_ms as f64 / 1000.0);
                results.push(BenchmarkEntry {
                    id: id.to_owned(),
                    label: label.to_owned(),
                    format,
                    method,
                    compressed_bytes,
                    ratio_percent,
                    elapsed_ms,
                    speed_mb_s: (speed_mb_s * 10.0).round() / 10.0,
                    is_fastest: false,
                    is_smallest: false,
                    error: None,
                });
            }
            Err(RustyRarError::Cancelled) => return Err(RustyRarError::Cancelled),
            Err(err) => {
                results.push(BenchmarkEntry {
                    id: id.to_owned(),
                    label: label.to_owned(),
                    format,
                    method,
                    compressed_bytes: 0,
                    ratio_percent: 0.0,
                    elapsed_ms: 0,
                    speed_mb_s: 0.0,
                    is_fastest: false,
                    is_smallest: false,
                    error: Some(err.to_string()),
                });
            }
        }
    }

    if let Some((fastest_idx, _)) = results
        .iter()
        .enumerate()
        .filter(|(_, r)| r.error.is_none())
        .min_by_key(|(_, r)| r.elapsed_ms)
    {
        results[fastest_idx].is_fastest = true;
    }

    if let Some((smallest_idx, _)) = results
        .iter()
        .enumerate()
        .filter(|(_, r)| r.error.is_none() && r.compressed_bytes > 0)
        .min_by_key(|(_, r)| r.compressed_bytes)
    {
        results[smallest_idx].is_smallest = true;
    }

    Ok(BenchmarkReport {
        original_bytes,
        file_count,
        results,
    })
}
