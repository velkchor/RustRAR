use rustyrar_core::{
    ArchiveFormat, CancelToken, CompressionLevel, CompressionMethodChoice, ConvertOptions,
    CreateOptions, EditArchiveOptions, ExtractOptions, ExtractTarget, PreviewContent,
    ProgressTracker, RustyRarError, convert_archive, create_archive, edit_archive, extract_archive,
    hash_archive_entry, list_archive, preview_entry, test_archive,
};
use std::fs;
use std::io::Write;
use tempfile::TempDir;

fn seed_sample_tree(root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let sub = root.join("project").join("src");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("main.rs"), "fn main() {\n    println!(\"hello rustyrar\");\n}\n").unwrap();
    fs::write(
        root.join("project").join("config.json"),
        "{\"name\":\"rustyrar\",\"threads\":4}\n",
    )
    .unwrap();
    // Create a compressible ~128 KB payload
    let large = "RustyRAR multi-threaded compression benchmark line.\n".repeat(2500);
    fs::write(root.join("project").join("log.txt"), large).unwrap();
    vec![root.join("project")]
}

#[test]
fn zip_roundtrip_and_preview() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let archive_path = tmp.path().join("bundle.zip");

    let tracker = ProgressTracker::noop("create");
    let cancel = CancelToken::new();
    let summary = create_archive(
        &CreateOptions {
            inputs,
            output_path: archive_path.clone(),
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Normal,
            method: CompressionMethodChoice::Auto,
            password: None,
            threads: 4,
            split_size_bytes: None,
            solid: false,
        },
        &tracker,
        &cancel,
    )
    .unwrap();
    assert_eq!(summary.files_processed, 3);

    let listing = list_archive(&archive_path, None).unwrap();
    assert_eq!(listing.format, ArchiveFormat::Zip);
    assert_eq!(listing.entry_count, 3);

    let preview = preview_entry(&archive_path, "project/src/main.rs", None).unwrap();
    match preview {
        PreviewContent::Text { text, language, .. } => {
            assert_eq!(language, "rust");
            assert!(text.contains("hello rustyrar"));
        }
        other => panic!("expected text preview, got {other:?}"),
    }

    let out_dir = tmp.path().join("extracted");
    let ex_summary = extract_archive(
        &ExtractOptions {
            archive_path: archive_path.clone(),
            target: ExtractTarget::Custom(out_dir.clone()),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        4,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert_eq!(ex_summary.files_processed, 3);
    assert!(out_dir.join("project/src/main.rs").exists());

    let test_res = test_archive(&archive_path, None, &ProgressTracker::noop("test"), &cancel).unwrap();
    assert!(test_res.ok);
    assert_eq!(test_res.files_tested, 3);
}

#[test]
fn zip_aes256_password_protection() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let archive_path = tmp.path().join("secret.zip");
    let cancel = CancelToken::new();

    create_archive(
        &CreateOptions {
            inputs,
            output_path: archive_path.clone(),
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Fast,
            method: CompressionMethodChoice::Auto,
            password: Some("hunter2-aes256".to_owned()),
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();

    let out_bad = tmp.path().join("bad");
    let err = extract_archive(
        &ExtractOptions {
            archive_path: archive_path.clone(),
            target: ExtractTarget::Custom(out_bad),
            password: Some("wrong-pw".to_owned()),
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap_err();
    assert!(matches!(
        err,
        RustyRarError::InvalidPassword | RustyRarError::PasswordRequired
    ));

    let out_ok = tmp.path().join("ok");
    let ok = extract_archive(
        &ExtractOptions {
            archive_path,
            target: ExtractTarget::Custom(out_ok.clone()),
            password: Some("hunter2-aes256".to_owned()),
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert_eq!(ok.files_processed, 3);
    assert!(out_ok.join("project/config.json").exists());
}

#[test]
fn sevenz_encrypted_and_targz_and_zst_roundtrips() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let cancel = CancelToken::new();

    // 7z with AES-256
    let sz_path = tmp.path().join("pack.7z");
    create_archive(
        &CreateOptions {
            inputs: inputs.clone(),
            output_path: sz_path.clone(),
            format: ArchiveFormat::SevenZ,
            level: CompressionLevel::Normal,
            method: CompressionMethodChoice::Auto,
            password: Some("7z-secret".to_owned()),
            threads: 0,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();

    let sz_out = tmp.path().join("sz_out");
    extract_archive(
        &ExtractOptions {
            archive_path: sz_path,
            target: ExtractTarget::Custom(sz_out.clone()),
            password: Some("7z-secret".to_owned()),
            selected_entries: vec![],
            overwrite: true,
        },
        0,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert!(sz_out.join("project/src/main.rs").exists());

    // .tar.gz
    let tgz_path = tmp.path().join("pack.tar.gz");
    create_archive(
        &CreateOptions {
            inputs,
            output_path: tgz_path.clone(),
            format: ArchiveFormat::TarGz,
            level: CompressionLevel::Maximum,
            method: CompressionMethodChoice::Auto,
            password: None,
            threads: 0,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();
    let tgz_out = tmp.path().join("tgz_out");
    extract_archive(
        &ExtractOptions {
            archive_path: tgz_path,
            target: ExtractTarget::Custom(tgz_out.clone()),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        0,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert!(tgz_out.join("project/log.txt").exists());

    // Single-file .zst
    let single_src = tmp.path().join("single.txt");
    fs::write(&single_src, "zstd frame content".repeat(200)).unwrap();
    let zst_path = tmp.path().join("single.txt.zst");
    create_archive(
        &CreateOptions {
            inputs: vec![single_src],
            output_path: zst_path.clone(),
            format: ArchiveFormat::Zst,
            level: CompressionLevel::Fast,
            method: CompressionMethodChoice::Auto,
            password: None,
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();
    let zst_out = tmp.path().join("zst_out");
    extract_archive(
        &ExtractOptions {
            archive_path: zst_path,
            target: ExtractTarget::Custom(zst_out.clone()),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert!(zst_out.join("single.txt").exists());
}

#[test]
fn blocks_zip_slip_malicious_archive() {
    let tmp = TempDir::new().unwrap();
    let evil_zip = tmp.path().join("evil.zip");
    {
        let file = fs::File::create(&evil_zip).unwrap();
        let mut zw = zip::ZipWriter::new(file);
        zw.start_file("../escaped.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        zw.write_all(b"pwned").unwrap();
        zw.finish().unwrap();
    }

    let dest = tmp.path().join("sandbox");
    let cancel = CancelToken::new();
    let res = extract_archive(
        &ExtractOptions {
            archive_path: evil_zip,
            target: ExtractTarget::Custom(dest),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    );

    assert!(matches!(res, Err(RustyRarError::UnsafePath { .. })));
    assert!(!tmp.path().join("escaped.txt").exists());
}

#[test]
fn cooperative_cancel_aborts_cleanly() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let archive_path = tmp.path().join("cancel.zip");
    let cancel = CancelToken::new();
    cancel.cancel();

    let res = create_archive(
        &CreateOptions {
            inputs,
            output_path: archive_path,
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Normal,
            method: CompressionMethodChoice::Auto,
            password: None,
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    );
    assert!(matches!(res, Err(RustyRarError::Cancelled)));
}

#[test]
fn pause_resume_and_eta_snapshot_work() {
    let cancel = CancelToken::new();
    let tracker = ProgressTracker::new("extract", 2, 1024 * 1024 * 10, |_| {});
    tracker.inc_bytes(1024 * 1024 * 2);
    let snap_active = tracker.snapshot();
    assert!(!snap_active.paused);

    cancel.pause();
    tracker.set_paused(true);
    assert!(cancel.is_paused());
    assert!(tracker.snapshot().paused);

    let c2 = cancel.clone();
    let h = std::thread::spawn(move || c2.wait_if_paused());
    std::thread::sleep(std::time::Duration::from_millis(60));
    cancel.resume();
    tracker.set_paused(false);
    assert!(h.join().unwrap().is_ok());
    assert!(!tracker.snapshot().paused);
}

#[test]
fn compression_methods_zip_and_7z_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let cancel = CancelToken::new();

    for method in [
        CompressionMethodChoice::Store,
        CompressionMethodChoice::Deflate,
        CompressionMethodChoice::Bzip2,
        CompressionMethodChoice::Zstd,
    ] {
        let out_zip = tmp.path().join(format!("m_{:?}.zip", method));
        create_archive(
            &CreateOptions {
                inputs: inputs.clone(),
                output_path: out_zip.clone(),
                format: ArchiveFormat::Zip,
                level: CompressionLevel::Fast,
                method,
                password: None,
                threads: 2,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();
        let tested = test_archive(&out_zip, None, &ProgressTracker::noop("test"), &cancel).unwrap();
        assert!(tested.ok);
        assert_eq!(tested.files_tested, 3);
    }

    for method in [
        CompressionMethodChoice::Lzma2,
        CompressionMethodChoice::Lzma,
    ] {
        let out_7z = tmp.path().join(format!("m_{:?}.7z", method));
        create_archive(
            &CreateOptions {
                inputs: inputs.clone(),
                output_path: out_7z.clone(),
                format: ArchiveFormat::SevenZ,
                level: CompressionLevel::Fast,
                method,
                password: None,
                threads: 0,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();
        let tested = test_archive(&out_7z, None, &ProgressTracker::noop("test"), &cancel).unwrap();
        assert!(tested.ok);
        assert_eq!(tested.files_tested, 3);
    }
}

#[test]
fn split_archive_create_and_transparent_extract() {
    let tmp = TempDir::new().unwrap();
    let payload = tmp.path().join("big.bin");
    // Uncompressible-ish data so split produces multiple volumes cleanly
    let bytes: Vec<u8> = (0..20_000u32).map(|i| ((i.wrapping_mul(31) ^ (i >> 3)) & 0xFF) as u8).collect();
    fs::write(&payload, &bytes).unwrap();

    let base_out = tmp.path().join("split_test.zip");
    let cancel = CancelToken::new();
    let summary = create_archive(
        &CreateOptions {
            inputs: vec![payload],
            output_path: base_out,
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Store,
            method: CompressionMethodChoice::Store,
            password: None,
            threads: 2,
            split_size_bytes: Some(8 * 1024), // 8 KB chunks -> 3 parts
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();

    assert!(summary.split_parts.unwrap_or(0) >= 3);
    let part1 = tmp.path().join("split_test.zip.001");
    assert!(part1.exists());
    assert!(tmp.path().join("split_test.zip.002").exists());
    assert!(tmp.path().join("split_test.zip.003").exists());

    // List, hash, and extract directly from `.001`
    let listing = list_archive(&part1, None).unwrap();
    assert_eq!(listing.entry_count, 1);
    assert!(listing.format_label.contains("parts"));

    let hashes = hash_archive_entry(&part1, "big.bin", None).unwrap();
    assert_eq!(hashes.size, 20_000);
    assert_eq!(hashes.sha256.len(), 64);
    assert_eq!(hashes.md5.len(), 32);
    assert_eq!(hashes.blake3.len(), 64);

    let out_dir = tmp.path().join("split_extracted");
    extract_archive(
        &ExtractOptions {
            archive_path: part1,
            target: ExtractTarget::Custom(out_dir.clone()),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert_eq!(fs::read(out_dir.join("big.bin")).unwrap(), bytes);
}

#[test]
fn smart_extract_avoids_double_folder_and_wraps_loose_files() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();

    // Case 1: Single root folder `project/` inside `single_root.zip`
    let inputs = seed_sample_tree(tmp.path());
    let work1 = tmp.path().join("case1");
    fs::create_dir_all(&work1).unwrap();
    let zip1 = work1.join("single_root.zip");
    create_archive(
        &CreateOptions {
            inputs,
            output_path: zip1.clone(),
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Fast,
            method: CompressionMethodChoice::Deflate,
            password: None,
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();
    extract_archive(
        &ExtractOptions {
            archive_path: zip1,
            target: ExtractTarget::Smart,
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    // Should extract directly to work1/project/ (NOT work1/single_root/project/)
    assert!(work1.join("project/src/main.rs").exists());
    assert!(!work1.join("single_root").exists());

    // Case 2: Multiple loose files at root inside `loose.zip`
    let work2 = tmp.path().join("case2");
    fs::create_dir_all(&work2).unwrap();
    let a = tmp.path().join("a.txt");
    let b = tmp.path().join("b.txt");
    fs::write(&a, "alpha").unwrap();
    fs::write(&b, "beta").unwrap();
    let zip2 = work2.join("loose.zip");
    create_archive(
        &CreateOptions {
            inputs: vec![a, b],
            output_path: zip2.clone(),
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Fast,
            method: CompressionMethodChoice::Deflate,
            password: None,
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();
    extract_archive(
        &ExtractOptions {
            archive_path: zip2,
            target: ExtractTarget::Smart,
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        2,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    // Should wrap inside work2/loose/
    assert!(work2.join("loose/a.txt").exists());
    assert!(work2.join("loose/b.txt").exists());
}

#[test]
fn in_archive_edit_and_convert_and_pdf_preview() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let zip_path = tmp.path().join("editable.zip");
    let cancel = CancelToken::new();

    create_archive(
        &CreateOptions {
            inputs,
            output_path: zip_path.clone(),
            format: ArchiveFormat::Zip,
            level: CompressionLevel::Normal,
            method: CompressionMethodChoice::Deflate,
            password: None,
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();

    // Add a PDF file into `project/docs`, rename `project/config.json` -> `project/settings.json`, delete `project/log.txt`
    let extra_pdf = tmp.path().join("guide.pdf");
    fs::write(&extra_pdf, b"%PDF-1.4\n%minimal pdf stub\n").unwrap();

    edit_archive(
        &EditArchiveOptions {
            archive_path: zip_path.clone(),
            password: None,
            add_files: vec![extra_pdf],
            target_subpath: "project/docs".to_owned(),
            delete_entries: vec!["project/log.txt".to_owned()],
            renames: vec![(
                "project/config.json".to_owned(),
                "project/settings.json".to_owned(),
            )],
            level: CompressionLevel::Normal,
            method: CompressionMethodChoice::Zstd,
        },
        &ProgressTracker::noop("edit"),
        &cancel,
    )
    .unwrap();

    let listing = list_archive(&zip_path, None).unwrap();
    let paths: Vec<String> = listing.entries.iter().map(|e| e.path.clone()).collect();
    assert!(paths.contains(&"project/docs/guide.pdf".to_owned()));
    assert!(paths.contains(&"project/settings.json".to_owned()));
    assert!(!paths.contains(&"project/config.json".to_owned()));
    assert!(!paths.contains(&"project/log.txt".to_owned()));

    // Verify PDF preview payload
    let pdf_prev = preview_entry(&zip_path, "project/docs/guide.pdf", None).unwrap();
    assert!(matches!(pdf_prev, PreviewContent::Pdf { .. }));

    // Convert edited `.zip` -> `.7z`
    let converted_7z = tmp.path().join("converted.7z");
    convert_archive(
        &ConvertOptions {
            source_path: zip_path,
            output_path: converted_7z.clone(),
            target_format: ArchiveFormat::SevenZ,
            level: CompressionLevel::Fast,
            method: CompressionMethodChoice::Lzma2,
            source_password: None,
            target_password: None,
            threads: 2,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("convert"),
        &cancel,
    )
    .unwrap();

    let sz_listing = list_archive(&converted_7z, None).unwrap();
    let sz_paths: Vec<String> = sz_listing.entries.iter().map(|e| e.path.clone()).collect();
    assert!(sz_paths.contains(&"project/settings.json".to_owned()));
    assert!(sz_paths.contains(&"project/docs/guide.pdf".to_owned()));
}


#[test]
fn tar_bz2_tar_xz_bz2_xz_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let cancel = CancelToken::new();

    for (name, fmt) in [
        ("bundle.tar.bz2", ArchiveFormat::TarBz2),
        ("bundle.tar.xz", ArchiveFormat::TarXz),
    ] {
        let out = tmp.path().join(name);
        create_archive(
            &CreateOptions {
                inputs: inputs.clone(),
                output_path: out.clone(),
                format: fmt,
                level: CompressionLevel::Fast,
                method: CompressionMethodChoice::Auto,
                password: None,
                threads: 2,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();

        let listing = list_archive(&out, None).unwrap();
        assert_eq!(listing.format, fmt);
        assert_eq!(listing.entry_count, 3);

        let tested = test_archive(&out, None, &ProgressTracker::noop("test"), &cancel).unwrap();
        assert!(tested.ok);
        assert_eq!(tested.files_tested, 3);

        let hashes = hash_archive_entry(&out, "project/config.json", None).unwrap();
        assert_eq!(hashes.sha256.len(), 64);

        let extract_dir = tmp.path().join(format!("out_{name}"));
        extract_archive(
            &ExtractOptions {
                archive_path: out,
                target: ExtractTarget::Custom(extract_dir.clone()),
                password: None,
                selected_entries: vec![],
                overwrite: true,
            },
            2,
            &ProgressTracker::noop("extract"),
            &cancel,
        )
        .unwrap();
        assert!(extract_dir.join("project/config.json").exists());
    }

    // Single-stream .bz2 and .xz
    let single = tmp.path().join("notes.txt");
    fs::write(&single, "single stream compression check\n".repeat(40)).unwrap();
    for (name, fmt) in [("notes.txt.bz2", ArchiveFormat::Bz2), ("notes.txt.xz", ArchiveFormat::Xz)] {
        let out = tmp.path().join(name);
        create_archive(
            &CreateOptions {
                inputs: vec![single.clone()],
                output_path: out.clone(),
                format: fmt,
                level: CompressionLevel::Fast,
                method: CompressionMethodChoice::Auto,
                password: None,
                threads: 0,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();
        let listing = list_archive(&out, None).unwrap();
        assert_eq!(listing.format, fmt);
        assert_eq!(listing.entry_count, 1);

        let extract_dir = tmp.path().join(format!("out_{name}"));
        extract_archive(
            &ExtractOptions {
                archive_path: out,
                target: ExtractTarget::Custom(extract_dir.clone()),
                password: None,
                selected_entries: vec![],
                overwrite: true,
            },
            0,
            &ProgressTracker::noop("extract"),
            &cancel,
        )
        .unwrap();
        assert_eq!(
            fs::read_to_string(extract_dir.join("notes.txt")).unwrap(),
            fs::read_to_string(&single).unwrap()
        );
    }
}

#[test]
fn iso9660_read_list_extract_preview_hash() {
    let tmp = TempDir::new().unwrap();
    let iso_path = tmp.path().join("disc.iso");

    // Build a minimal spec-compliant ISO-9660 image:
    // Sectors 0..15: zeros
    // Sector 16: Primary Volume Descriptor pointing to root dir at LBA 18
    // Sector 17: Volume Descriptor Set Terminator (type 255)
    // Sector 18: Root directory containing HELLO.TXT;1 at LBA 19
    // Sector 19: File payload
    let payload = b"Hello from ISO-9660 pure Rust reader!\n";
    let mut img = vec![0u8; 20 * 2048];

    // PVD at sector 16
    let pvd = &mut img[16 * 2048..17 * 2048];
    pvd[0] = 1; // Primary Volume Descriptor
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 1; // Version
    // Root directory record at PVD[156..190]
    pvd[156] = 34; // record len
    pvd[158..162].copy_from_slice(&18u32.to_le_bytes()); // root LBA = 18
    pvd[166..170].copy_from_slice(&2048u32.to_le_bytes()); // root size = 2048
    pvd[181] = 0x02; // directory flag
    pvd[188] = 1; // name len = 1
    pvd[189] = 0x00; // root identifier

    // VDST at sector 17
    let vdst = &mut img[17 * 2048..18 * 2048];
    vdst[0] = 255;
    vdst[1..6].copy_from_slice(b"CD001");
    vdst[6] = 1;

    // Root directory at sector 18
    let root = &mut img[18 * 2048..19 * 2048];
    let fname = b"HELLO.TXT;1";
    let rec_len = (33 + fname.len() + (fname.len() % 2 == 0) as usize) as u8;
    root[0] = rec_len;
    root[2..6].copy_from_slice(&19u32.to_le_bytes()); // file LBA = 19
    root[10..14].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    root[18..25].copy_from_slice(&[126, 5, 10, 12, 30, 0, 0]); // 2026-05-10 12:30:00
    root[25] = 0x00; // regular file
    root[32] = fname.len() as u8;
    root[33..33 + fname.len()].copy_from_slice(fname);

    // Payload at sector 19
    img[19 * 2048..19 * 2048 + payload.len()].copy_from_slice(payload);
    fs::write(&iso_path, &img).unwrap();

    let listing = list_archive(&iso_path, None).unwrap();
    assert_eq!(listing.format, ArchiveFormat::Iso);
    assert_eq!(listing.entry_count, 1);
    assert_eq!(listing.entries[0].path, "HELLO.TXT");

    let prev = preview_entry(&iso_path, "HELLO.TXT", None).unwrap();
    match prev {
        PreviewContent::Text { text, .. } => assert!(text.contains("ISO-9660")),
        other => panic!("expected text preview, got {other:?}"),
    }

    let hashes = hash_archive_entry(&iso_path, "HELLO.TXT", None).unwrap();
    assert_eq!(hashes.size, payload.len() as u64);

    let cancel = CancelToken::new();
    let tested = test_archive(&iso_path, None, &ProgressTracker::noop("test"), &cancel).unwrap();
    assert!(tested.ok);
    assert_eq!(tested.files_tested, 1);

    let dest = tmp.path().join("iso_out");
    extract_archive(
        &ExtractOptions {
            archive_path: iso_path,
            target: ExtractTarget::Custom(dest.clone()),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        0,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert_eq!(fs::read(dest.join("HELLO.TXT")).unwrap(), payload);
}

#[test]
fn zip_comment_diff_and_benchmark_work() {
    let tmp = TempDir::new().unwrap();
    let dir_a = tmp.path().join("v1");
    let dir_b = tmp.path().join("v2");
    fs::create_dir_all(&dir_a).unwrap();
    fs::create_dir_all(&dir_b).unwrap();

    fs::write(dir_a.join("same.txt"), "unchanged content\n".repeat(30)).unwrap();
    fs::write(dir_a.join("changed.txt"), "version 1 payload\n".repeat(30)).unwrap();
    fs::write(dir_a.join("removed.txt"), "gone in v2").unwrap();

    fs::write(dir_b.join("same.txt"), "unchanged content\n".repeat(30)).unwrap();
    fs::write(dir_b.join("changed.txt"), "version 2 payload updated!\n".repeat(35)).unwrap();
    fs::write(dir_b.join("added.txt"), "brand new file").unwrap();

    let zip_a = tmp.path().join("v1.zip");
    let zip_b = tmp.path().join("v2.zip");
    let cancel = CancelToken::new();

    for (inputs, out) in [
        (vec![dir_a.join("same.txt"), dir_a.join("changed.txt"), dir_a.join("removed.txt")], &zip_a),
        (vec![dir_b.join("same.txt"), dir_b.join("changed.txt"), dir_b.join("added.txt")], &zip_b),
    ] {
        create_archive(
            &CreateOptions {
                inputs,
                output_path: out.clone(),
                format: ArchiveFormat::Zip,
                level: CompressionLevel::Normal,
                method: CompressionMethodChoice::Deflate,
                password: None,
                threads: 2,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();
    }

    // ZIP comment set & read
    let saved_cmt = rustyrar_core::set_archive_comment(&zip_a, "Release v1 build note").unwrap();
    assert_eq!(saved_cmt.comment.as_deref(), Some("Release v1 build note"));
    assert!(saved_cmt.editable);
    let read_cmt = rustyrar_core::get_archive_comment(&zip_a, None).unwrap();
    assert_eq!(read_cmt.comment.as_deref(), Some("Release v1 build note"));

    // Diff v1.zip vs v2.zip
    let diff = rustyrar_core::diff_archives(&zip_a, &zip_b, None, None).unwrap();
    assert_eq!(diff.added_count, 1);
    assert_eq!(diff.removed_count, 1);
    assert_eq!(diff.modified_count, 1);
    assert_eq!(diff.unchanged_count, 1);

    // Quick benchmark
    let bench = rustyrar_core::benchmark_compression(&[dir_b], CompressionLevel::Fast, 2, &cancel).unwrap();
    assert_eq!(bench.file_count, 3);
    assert!(bench.original_bytes > 0);
    assert_eq!(bench.results.len(), 6);
    assert!(bench.results.iter().all(|r| r.error.is_none() && r.compressed_bytes > 0));
    assert!(bench.results.iter().any(|r| r.is_fastest));
    assert!(bench.results.iter().any(|r| r.is_smallest));
}

#[test]
fn ultra_compression_and_solid_7z_roundtrip() {
    let tmp = TempDir::new().unwrap();
    let dir = tmp.path().join("corpus");
    fs::create_dir_all(&dir).unwrap();
    let shared_chunk = "RustRAR ultra compression dictionary block 0123456789.\n".repeat(400);
    // Multiple similar files where solid 7z shines compared to non-solid 7z
    for i in 0..4 {
        fs::write(
            dir.join(format!("part_{i}.txt")),
            format!("header-{i}\n{shared_chunk}footer-{i}\n"),
        )
        .unwrap();
    }
    fs::write(dir.join("empty.txt"), "").unwrap();

    let cancel = CancelToken::new();

    // 1. Solid 7Z Ultra vs non-solid 7Z Ultra
    let sz_nonsolid = tmp.path().join("nonsolid.7z");
    let sz_solid = tmp.path().join("solid.7z");
    create_archive(
        &CreateOptions {
            inputs: vec![dir.clone()],
            output_path: sz_nonsolid.clone(),
            format: ArchiveFormat::SevenZ,
            level: CompressionLevel::Ultra,
            method: CompressionMethodChoice::Lzma2,
            password: None,
            threads: 0,
            split_size_bytes: None,
            solid: false,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();
    create_archive(
        &CreateOptions {
            inputs: vec![dir.clone()],
            output_path: sz_solid.clone(),
            format: ArchiveFormat::SevenZ,
            level: CompressionLevel::Ultra,
            method: CompressionMethodChoice::Lzma2,
            password: None,
            threads: 0,
            split_size_bytes: None,
            solid: true,
        },
        &ProgressTracker::noop("create"),
        &cancel,
    )
    .unwrap();

    let nonsolid_len = fs::metadata(&sz_nonsolid).unwrap().len();
    let solid_len = fs::metadata(&sz_solid).unwrap().len();
    assert!(
        solid_len < nonsolid_len,
        "solid 7z ({solid_len} B) should be smaller than non-solid 7z ({nonsolid_len} B)"
    );

    let out_solid = tmp.path().join("out_solid");
    let ex = extract_archive(
        &ExtractOptions {
            archive_path: sz_solid.clone(),
            target: ExtractTarget::Custom(out_solid.clone()),
            password: None,
            selected_entries: vec![],
            overwrite: true,
        },
        0,
        &ProgressTracker::noop("extract"),
        &cancel,
    )
    .unwrap();
    assert_eq!(ex.files_processed, 5);
    assert_eq!(
        fs::read_to_string(out_solid.join("corpus/part_2.txt")).unwrap(),
        format!("header-2\n{shared_chunk}footer-2\n")
    );
    assert_eq!(fs::read_to_string(out_solid.join("corpus/empty.txt")).unwrap(), "");

    // 2. ZIP + Zstd Ultra (level 22) & TAR.ZST Ultra (level 22 + LDM) & TAR.XZ Ultra (preset 9)
    for (name, fmt, method) in [
        ("ultra.zip", ArchiveFormat::Zip, CompressionMethodChoice::Zstd),
        ("ultra.tar.zst", ArchiveFormat::TarZst, CompressionMethodChoice::Zstd),
        ("ultra.tar.xz", ArchiveFormat::TarXz, CompressionMethodChoice::Lzma2),
    ] {
        let out = tmp.path().join(name);
        create_archive(
            &CreateOptions {
                inputs: vec![dir.clone()],
                output_path: out.clone(),
                format: fmt,
                level: CompressionLevel::Ultra,
                method,
                password: None,
                threads: 2,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();
        let tested = test_archive(&out, None, &ProgressTracker::noop("test"), &cancel).unwrap();
        assert!(tested.ok);
        assert_eq!(tested.files_tested, 5);
    }
}

#[test]
fn empty_inputs_rejected_without_panic() {
    let tmp = TempDir::new().unwrap();
    let cancel = CancelToken::new();
    for (name, fmt) in [
        ("empty.zst", ArchiveFormat::Zst),
        ("empty.tar.zst", ArchiveFormat::TarZst),
        ("empty.zip", ArchiveFormat::Zip),
        ("empty.7z", ArchiveFormat::SevenZ),
    ] {
        let res = create_archive(
            &CreateOptions {
                inputs: vec![],
                output_path: tmp.path().join(name),
                format: fmt,
                level: CompressionLevel::Normal,
                method: CompressionMethodChoice::Auto,
                password: None,
                threads: 0,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        );
        assert!(matches!(res, Err(RustyRarError::InvalidInput(_))));
    }
}

#[test]
fn tar_family_in_archive_edit_add_rename_delete() {
    let tmp = TempDir::new().unwrap();
    let inputs = seed_sample_tree(tmp.path());
    let extra = tmp.path().join("extra.txt");
    fs::write(&extra, b"hello tar edit").unwrap();
    let cancel = CancelToken::new();

    for (name, fmt) in [
        ("edit.tar", ArchiveFormat::Tar),
        ("edit.tar.gz", ArchiveFormat::TarGz),
        ("edit.tar.zst", ArchiveFormat::TarZst),
    ] {
        let arch = tmp.path().join(name);
        create_archive(
            &CreateOptions {
                inputs: inputs.clone(),
                output_path: arch.clone(),
                format: fmt,
                level: CompressionLevel::Fast,
                method: CompressionMethodChoice::Auto,
                password: None,
                threads: 0,
                split_size_bytes: None,
                solid: false,
            },
            &ProgressTracker::noop("create"),
            &cancel,
        )
        .unwrap();

        edit_archive(
            &EditArchiveOptions {
                archive_path: arch.clone(),
                password: None,
                add_files: vec![extra.clone()],
                target_subpath: "project/added".to_owned(),
                delete_entries: vec!["project/log.txt".to_owned()],
                renames: vec![(
                    "project/config.json".to_owned(),
                    "project/settings.json".to_owned(),
                )],
                level: CompressionLevel::Fast,
                method: CompressionMethodChoice::Auto,
            },
            &ProgressTracker::noop("edit"),
            &cancel,
        )
        .unwrap();

        let listing = list_archive(&arch, None).unwrap();
        let paths: Vec<String> = listing.entries.iter().map(|e| e.path.clone()).collect();
        assert!(paths.contains(&"project/added/extra.txt".to_owned()), "{name}: missing added file");
        assert!(paths.contains(&"project/settings.json".to_owned()), "{name}: missing renamed file");
        assert!(!paths.contains(&"project/config.json".to_owned()), "{name}: old name still present");
        assert!(!paths.contains(&"project/log.txt".to_owned()), "{name}: deleted file still present");
    }
}
