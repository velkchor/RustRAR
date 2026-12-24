use crate::context_menu;
use crate::file_assoc::{self, ALL_ARCHIVE_EXTS};
use crate::i18n::{language_meta, LANGUAGES};
use crate::prefs::{
    methods_for_format, preset_config, CompressionMode, CompressionPreset,
};
use crate::state::{
    format_bytes, path_basename, pick_archive_file, replace_archive_ext, ExtractModeChoice,
    PendingPasswordAction, RustRarApp, SplitPreset,
};
use crate::theme::{palette, DensityMode, THEMES};
use crate::win32;
use egui::{Align2, Color32, CornerRadius, RichText, Stroke, Vec2};
use rustyrar_core::{
    set_archive_comment, ArchiveFormat, CompressionLevel, CompressionMethodChoice, ConvertOptions,
    CreateOptions, DiffStatus, ExtractTarget,
};
use std::path::{Path, PathBuf};

const CREATABLE_FORMATS: &[(ArchiveFormat, &str)] = &[
    (ArchiveFormat::Zip, "ZIP (.zip)"),
    (ArchiveFormat::SevenZ, "7-Zip (.7z)"),
    (ArchiveFormat::TarZst, "TAR + Zstd (.tar.zst)"),
    (ArchiveFormat::TarXz, "TAR + XZ (.tar.xz)"),
    (ArchiveFormat::TarBz2, "TAR + Bzip2 (.tar.bz2)"),
    (ArchiveFormat::TarGz, "TAR + GZip (.tar.gz)"),
    (ArchiveFormat::Tar, "TAR (.tar)"),
    (ArchiveFormat::Zst, "Zstandard (.zst)"),
    (ArchiveFormat::Gz, "GZip (.gz)"),
    (ArchiveFormat::Xz, "XZ (.xz)"),
    (ArchiveFormat::Bz2, "Bzip2 (.bz2)"),
];

const CONVERTIBLE_FORMATS: &[(ArchiveFormat, &str)] = &[
    (ArchiveFormat::SevenZ, "7-Zip (.7z)"),
    (ArchiveFormat::Zip, "ZIP (.zip)"),
    (ArchiveFormat::TarZst, "TAR + Zstd (.tar.zst)"),
    (ArchiveFormat::TarXz, "TAR + XZ (.tar.xz)"),
    (ArchiveFormat::TarBz2, "TAR + Bzip2 (.tar.bz2)"),
    (ArchiveFormat::TarGz, "TAR + GZip (.tar.gz)"),
    (ArchiveFormat::Tar, "TAR (.tar)"),
];

const ALL_LEVELS: &[CompressionLevel] = &[
    CompressionLevel::Store,
    CompressionLevel::Fast,
    CompressionLevel::Normal,
    CompressionLevel::Maximum,
    CompressionLevel::Ultra,
];

fn level_label(i18n: &crate::i18n::I18n, l: CompressionLevel) -> String {
    match l {
        CompressionLevel::Store => i18n.t("levelStore").to_owned(),
        CompressionLevel::Fast => i18n.t("levelFast").to_owned(),
        CompressionLevel::Normal => i18n.t("levelNormal").to_owned(),
        CompressionLevel::Maximum => i18n.t("levelMaximum").to_owned(),
        CompressionLevel::Ultra => i18n.t("levelUltra").to_owned(),
    }
}

fn method_label(i18n: &crate::i18n::I18n, m: CompressionMethodChoice) -> String {
    match m {
        CompressionMethodChoice::Auto => i18n.t("methodAuto").to_owned(),
        CompressionMethodChoice::Store => i18n.t("methodStore").to_owned(),
        CompressionMethodChoice::Deflate => i18n.t("methodDeflate").to_owned(),
        CompressionMethodChoice::Bzip2 => i18n.t("methodBzip2").to_owned(),
        CompressionMethodChoice::Zstd => i18n.t("methodZstd").to_owned(),
        CompressionMethodChoice::Lzma2 => i18n.t("methodLzma2").to_owned(),
        CompressionMethodChoice::Lzma => i18n.t("methodLzma").to_owned(),
    }
}

fn split_label(i18n: &crate::i18n::I18n, s: SplitPreset) -> String {
    match s {
        SplitPreset::Off => i18n.t("splitOff").to_owned(),
        SplitPreset::Mb10 => "10 MB (.001)".to_owned(),
        SplitPreset::Mb25 => "25 MB (.001)".to_owned(),
        SplitPreset::Mb100 => "100 MB (.001)".to_owned(),
        SplitPreset::Mb700 => "700 MB — CD (.001)".to_owned(),
        SplitPreset::Gb4 => "4 GB — FAT32 (.001)".to_owned(),
        SplitPreset::Custom => i18n.t("splitCustom").to_owned(),
    }
}

pub fn show_all_dialogs(app: &mut RustRarApp, ctx: &egui::Context) {
    show_create_dialog(app, ctx);
    show_convert_dialog(app, ctx);
    show_extract_dialog(app, ctx);
    show_settings_dialog(app, ctx);
    show_diff_dialog(app, ctx);
    show_benchmark_dialog(app, ctx);
    show_comment_dialog(app, ctx);
    show_rename_dialog(app, ctx);
    show_delete_confirm_dialog(app, ctx);
    show_password_dialog(app, ctx);
    if !app.standalone_mode {
        show_operation_modal(app, ctx);
    }
}

fn show_create_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.create_dlg.open {
        return;
    }
    let p = palette(app.prefs.theme);
    let mut open = app.create_dlg.open;
    let mut confirm_opts: Option<CreateOptions> = None;

    egui::Window::new(app.i18n.t("createArchive"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(540.0)
        .show(ctx, |ui| {
            ui.label(RichText::new(app.i18n.t("createArchiveDesc")).color(p.text_muted).size(12.0));
            ui.add_space(6.0);

            // Source files & folders
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(app.i18n.tf(
                        "sourceFilesFolders",
                        &[("count", app.create_dlg.inputs.len().to_string())],
                    ))
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(app.i18n.t("addFolders")).clicked() {
                        if let Some(dirs) = rfd::FileDialog::new()
                            .set_title(app.i18n.t("selectFoldersToCompress"))
                            .pick_folders()
                        {
                            for d in dirs {
                                if !app.create_dlg.inputs.contains(&d) {
                                    app.create_dlg.inputs.push(d);
                                }
                            }
                            if app.create_dlg.output_path.is_empty() {
                                if let Some(first) = app.create_dlg.inputs.first() {
                                    app.create_dlg.output_path =
                                        crate::state::default_output_for_input(
                                            first,
                                            app.create_dlg.format,
                                        );
                                }
                            }
                        }
                    }
                    if ui.button(app.i18n.t("addFiles")).clicked() {
                        if let Some(files) = rfd::FileDialog::new()
                            .set_title(app.i18n.t("selectFilesToCompress"))
                            .pick_files()
                        {
                            for f in files {
                                if !app.create_dlg.inputs.contains(&f) {
                                    app.create_dlg.inputs.push(f);
                                }
                            }
                            if app.create_dlg.output_path.is_empty() {
                                if let Some(first) = app.create_dlg.inputs.first() {
                                    app.create_dlg.output_path =
                                        crate::state::default_output_for_input(
                                            first,
                                            app.create_dlg.format,
                                        );
                                }
                            }
                        }
                    }
                });
            });

            egui::Frame::group(ui.style())
                .fill(p.field_bg)
                .stroke(Stroke::new(1.0_f32, p.line))
                .corner_radius(CornerRadius::same(4))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(88.0).show(ui, |ui| {
                        if app.create_dlg.inputs.is_empty() {
                            ui.label(
                                RichText::new(app.i18n.t("noInputsSelected"))
                                    .color(p.text_subtle)
                                    .size(12.0),
                            );
                        } else {
                            let mut remove_idx = None;
                            for (i, item) in app.create_dlg.inputs.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(item.to_string_lossy().as_ref())
                                            .monospace()
                                            .size(11.5),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("×").clicked() {
                                                remove_idx = Some(i);
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(idx) = remove_idx {
                                app.create_dlg.inputs.remove(idx);
                            }
                        }
                    });
                });

            ui.add_space(6.0);

            // Quick Compression Profile bar (Auto / Fast / Balanced / Maximum / Ultra)
            ui.label(RichText::new(app.i18n.t("compressionPreset")).strong());
            ui.horizontal_wrapped(|ui| {
                let presets = [
                    (CompressionPreset::Auto, app.i18n.t("presetAuto")),
                    (CompressionPreset::Fast, app.i18n.t("presetFast")),
                    (CompressionPreset::Balanced, app.i18n.t("presetBalanced")),
                    (CompressionPreset::Maximum, app.i18n.t("presetMax")),
                    (CompressionPreset::Ultra, app.i18n.t("presetUltra")),
                ];
                for (preset, lbl) in presets {
                    let cfg = preset_config(preset);
                    let active = app.create_dlg.format == cfg.format
                        && app.create_dlg.method == cfg.method
                        && app.create_dlg.level == cfg.level
                        && (cfg.format != ArchiveFormat::SevenZ || app.create_dlg.solid == cfg.solid);
                    let btn = egui::Button::new(
                        RichText::new(lbl).color(if active { p.on_signal } else { p.text }),
                    )
                    .fill(if active { p.signal } else { p.surface });
                    if ui.add(btn).clicked() {
                        app.create_dlg.format = cfg.format;
                        app.create_dlg.method = cfg.method;
                        app.create_dlg.level = cfg.level;
                        app.create_dlg.solid = cfg.solid;
                        if !cfg.format.supports_encryption() {
                            app.create_dlg.encrypt = false;
                            app.create_dlg.password.clear();
                        }
                        if !app.create_dlg.output_path.is_empty() {
                            app.create_dlg.output_path = replace_archive_ext(
                                Path::new(&app.create_dlg.output_path),
                                cfg.format,
                            )
                            .to_string_lossy()
                            .into_owned();
                        }
                    }
                }
            });

            ui.add_space(6.0);

            // Format / Method / Level grid
            egui::Grid::new("create_fmt_grid")
                .num_columns(3)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(app.i18n.t("archiveFormat"));
                    ui.label(app.i18n.t("compressionMethod"));
                    ui.label(app.i18n.t("compressionLevel"));
                    ui.end_row();

                    let prev_fmt = app.create_dlg.format;
                    egui::ComboBox::from_id_salt("create_format")
                        .width(155.0)
                        .selected_text(app.create_dlg.format.label())
                        .show_ui(ui, |ui| {
                            for &(fmt, lbl) in CREATABLE_FORMATS {
                                ui.selectable_value(&mut app.create_dlg.format, fmt, lbl);
                            }
                        });
                    if app.create_dlg.format != prev_fmt {
                        let allowed = methods_for_format(app.create_dlg.format);
                        if !allowed.contains(&app.create_dlg.method) {
                            app.create_dlg.method = allowed[0];
                        }
                        if !app.create_dlg.format.supports_encryption() {
                            app.create_dlg.encrypt = false;
                            app.create_dlg.password.clear();
                        }
                        if !app.create_dlg.output_path.is_empty() {
                            app.create_dlg.output_path = replace_archive_ext(
                                Path::new(&app.create_dlg.output_path),
                                app.create_dlg.format,
                            )
                            .to_string_lossy()
                            .into_owned();
                        }
                    }

                    let allowed = methods_for_format(app.create_dlg.format);
                    egui::ComboBox::from_id_salt("create_method")
                        .width(165.0)
                        .selected_text(method_label(&app.i18n, app.create_dlg.method))
                        .show_ui(ui, |ui| {
                            for &m in allowed {
                                ui.selectable_value(
                                    &mut app.create_dlg.method,
                                    m,
                                    method_label(&app.i18n, m),
                                );
                            }
                        });

                    egui::ComboBox::from_id_salt("create_level")
                        .width(155.0)
                        .selected_text(level_label(&app.i18n, app.create_dlg.level))
                        .show_ui(ui, |ui| {
                            for &l in ALL_LEVELS {
                                ui.selectable_value(
                                    &mut app.create_dlg.level,
                                    l,
                                    level_label(&app.i18n, l),
                                );
                            }
                        });
                    ui.end_row();
                });

            if app.create_dlg.format == ArchiveFormat::SevenZ {
                ui.add_space(4.0);
                ui.checkbox(&mut app.create_dlg.solid, app.i18n.t("solidArchive"));
                ui.label(
                    RichText::new(app.i18n.t("solidArchiveDesc"))
                        .color(p.text_subtle)
                        .size(11.0),
                );
            }

            ui.add_space(6.0);

            // Split Volumes & Threads
            ui.horizontal(|ui| {
                ui.label(app.i18n.t("splitVolumes"));
                egui::ComboBox::from_id_salt("create_split")
                    .width(175.0)
                    .selected_text(split_label(&app.i18n, app.create_dlg.split))
                    .show_ui(ui, |ui| {
                        for s in [
                            SplitPreset::Off,
                            SplitPreset::Mb10,
                            SplitPreset::Mb25,
                            SplitPreset::Mb100,
                            SplitPreset::Mb700,
                            SplitPreset::Gb4,
                            SplitPreset::Custom,
                        ] {
                            ui.selectable_value(
                                &mut app.create_dlg.split,
                                s,
                                split_label(&app.i18n, s),
                            );
                        }
                    });
                if app.create_dlg.split == SplitPreset::Custom {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.create_dlg.custom_split_mb)
                            .desired_width(64.0),
                    );
                    ui.label("MB");
                }
                ui.add_space(12.0);
                ui.label(app.i18n.t("workerThreads"));
                ui.add(
                    egui::TextEdit::singleline(&mut app.create_dlg.threads).desired_width(48.0),
                );
            });

            ui.add_space(6.0);

            // Output path
            ui.label(app.i18n.t("destinationArchive"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.create_dlg.output_path)
                        .desired_width(415.0)
                        .hint_text(r"C:\Users\...\archive.zip"),
                );
                if ui.button(app.i18n.t("browse")).clicked() {
                    let ext = app.create_dlg.format.extension();
                    let mut fd = rfd::FileDialog::new()
                        .set_title(app.i18n.t("createArchive"))
                        .set_file_name(format!("archive.{ext}"));
                    if let Some(parent) = Path::new(&app.create_dlg.output_path).parent() {
                        if parent.exists() {
                            fd = fd.set_directory(parent);
                        }
                    }
                    if let Some(p_out) = fd.save_file() {
                        app.create_dlg.output_path = p_out.to_string_lossy().into_owned();
                    }
                }
            });

            // AES-256 Encryption
            ui.add_space(4.0);
            let supports_aes = app.create_dlg.format.supports_encryption();
            ui.add_enabled(
                supports_aes,
                egui::Checkbox::new(&mut app.create_dlg.encrypt, app.i18n.t("aesEncryption")),
            );
            if app.create_dlg.encrypt && supports_aes {
                ui.horizontal(|ui| {
                    ui.label(app.i18n.t("encryptionPassword"));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.create_dlg.password)
                            .password(true)
                            .desired_width(280.0),
                    );
                });
            }

            if let Some(ref err) = app.create_dlg.error {
                ui.add_space(4.0);
                ui.label(RichText::new(err).color(p.danger));
            }

            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let primary = egui::Button::new(
                    RichText::new(app.i18n.t("createArchive"))
                        .color(p.on_signal)
                        .strong(),
                )
                .fill(p.signal);
                if ui.add(primary).clicked() {
                    if app.create_dlg.inputs.is_empty() {
                        app.create_dlg.error = Some(app.i18n.t("errAddInput").to_owned());
                    } else if app.create_dlg.output_path.trim().is_empty() {
                        app.create_dlg.error = Some(app.i18n.t("errChooseOutput").to_owned());
                    } else if app.create_dlg.encrypt && app.create_dlg.password.trim().is_empty() {
                        app.create_dlg.error = Some(app.i18n.t("errEnterAesPassword").to_owned());
                    } else {
                        confirm_opts = Some(CreateOptions {
                            inputs: app.create_dlg.inputs.clone(),
                            output_path: PathBuf::from(app.create_dlg.output_path.trim()),
                            format: app.create_dlg.format,
                            level: app.create_dlg.level,
                            method: app.create_dlg.method,
                            password: if app.create_dlg.encrypt && supports_aes {
                                Some(app.create_dlg.password.clone())
                            } else {
                                None
                            },
                            threads: app
                                .create_dlg
                                .threads
                                .trim()
                                .parse::<usize>()
                                .unwrap_or(0)
                                .min(64),
                            split_size_bytes: app
                                .create_dlg
                                .split
                                .resolve_bytes(&app.create_dlg.custom_split_mb),
                            solid: app.create_dlg.format == ArchiveFormat::SevenZ
                                && app.create_dlg.solid,
                        });
                    }
                }
                if ui.button(app.i18n.t("cancel")).clicked() {
                    app.create_dlg.open = false;
                }
            });
        });

    if !open {
        app.create_dlg.open = false;
    }
    if let Some(opts) = confirm_opts {
        app.create_dlg.open = false;
        app.start_create(ctx, opts);
    }
}

fn show_convert_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.convert_dlg.open {
        return;
    }
    let Some(source_path) = app.listing.as_ref().map(|l| l.archive_path.clone()) else {
        app.convert_dlg.open = false;
        return;
    };
    let p = palette(app.prefs.theme);
    let mut open = app.convert_dlg.open;
    let mut confirm_opts: Option<ConvertOptions> = None;

    egui::Window::new(app.i18n.t("convertArchiveTitle"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(530.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(app.i18n.t("convertArchiveDesc"))
                    .color(p.text_muted)
                    .size(12.0),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(source_path.to_string_lossy().as_ref())
                    .monospace()
                    .size(11.5)
                    .color(p.text_subtle),
            );
            ui.add_space(6.0);

            // Quick presets
            ui.horizontal_wrapped(|ui| {
                for (preset, lbl) in [
                    (CompressionPreset::Auto, app.i18n.t("presetAuto")),
                    (CompressionPreset::Fast, app.i18n.t("presetFast")),
                    (CompressionPreset::Balanced, app.i18n.t("presetBalanced")),
                    (CompressionPreset::Maximum, app.i18n.t("presetMax")),
                    (CompressionPreset::Ultra, app.i18n.t("presetUltra")),
                ] {
                    let cfg = preset_config(preset);
                    let active = app.convert_dlg.format == cfg.format
                        && app.convert_dlg.method == cfg.method
                        && app.convert_dlg.level == cfg.level
                        && (cfg.format != ArchiveFormat::SevenZ
                            || app.convert_dlg.solid == cfg.solid);
                    let btn = egui::Button::new(
                        RichText::new(lbl).color(if active { p.on_signal } else { p.text }),
                    )
                    .fill(if active { p.signal } else { p.surface });
                    if ui.add(btn).clicked() {
                        app.convert_dlg.format = cfg.format;
                        app.convert_dlg.method = cfg.method;
                        app.convert_dlg.level = cfg.level;
                        app.convert_dlg.solid = cfg.solid;
                        app.convert_dlg.output_path =
                            replace_archive_ext(Path::new(&app.convert_dlg.output_path), cfg.format)
                                .to_string_lossy()
                                .into_owned();
                    }
                }
            });

            ui.add_space(6.0);
            egui::Grid::new("convert_fmt_grid")
                .num_columns(3)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(app.i18n.t("archiveFormat"));
                    ui.label(app.i18n.t("compressionMethod"));
                    ui.label(app.i18n.t("compressionLevel"));
                    ui.end_row();

                    let prev = app.convert_dlg.format;
                    egui::ComboBox::from_id_salt("convert_format")
                        .width(155.0)
                        .selected_text(app.convert_dlg.format.label())
                        .show_ui(ui, |ui| {
                            for &(fmt, lbl) in CONVERTIBLE_FORMATS {
                                ui.selectable_value(&mut app.convert_dlg.format, fmt, lbl);
                            }
                        });
                    if app.convert_dlg.format != prev {
                        let allowed = methods_for_format(app.convert_dlg.format);
                        if !allowed.contains(&app.convert_dlg.method) {
                            app.convert_dlg.method = allowed[0];
                        }
                        app.convert_dlg.output_path = replace_archive_ext(
                            Path::new(&app.convert_dlg.output_path),
                            app.convert_dlg.format,
                        )
                        .to_string_lossy()
                        .into_owned();
                    }

                    let allowed = methods_for_format(app.convert_dlg.format);
                    egui::ComboBox::from_id_salt("convert_method")
                        .width(160.0)
                        .selected_text(method_label(&app.i18n, app.convert_dlg.method))
                        .show_ui(ui, |ui| {
                            for &m in allowed {
                                ui.selectable_value(
                                    &mut app.convert_dlg.method,
                                    m,
                                    method_label(&app.i18n, m),
                                );
                            }
                        });

                    egui::ComboBox::from_id_salt("convert_level")
                        .width(155.0)
                        .selected_text(level_label(&app.i18n, app.convert_dlg.level))
                        .show_ui(ui, |ui| {
                            for &l in ALL_LEVELS {
                                ui.selectable_value(
                                    &mut app.convert_dlg.level,
                                    l,
                                    level_label(&app.i18n, l),
                                );
                            }
                        });
                    ui.end_row();
                });

            if app.convert_dlg.format == ArchiveFormat::SevenZ {
                ui.add_space(4.0);
                ui.checkbox(&mut app.convert_dlg.solid, app.i18n.t("solidArchive"));
            }

            ui.add_space(6.0);
            ui.label(app.i18n.t("destinationArchive"));
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.convert_dlg.output_path)
                        .desired_width(405.0),
                );
                if ui.button(app.i18n.t("browse")).clicked() {
                    if let Some(out) = rfd::FileDialog::new()
                        .set_title(app.i18n.t("convertArchiveTitle"))
                        .save_file()
                    {
                        app.convert_dlg.output_path = out.to_string_lossy().into_owned();
                    }
                }
            });

            let supports_aes = app.convert_dlg.format.supports_encryption();
            ui.add_space(4.0);
            ui.add_enabled(
                supports_aes,
                egui::Checkbox::new(&mut app.convert_dlg.encrypt, app.i18n.t("aesEncryption")),
            );
            if app.convert_dlg.encrypt && supports_aes {
                ui.add(
                    egui::TextEdit::singleline(&mut app.convert_dlg.password)
                        .password(true)
                        .desired_width(280.0),
                );
            }

            if let Some(ref err) = app.convert_dlg.error {
                ui.label(RichText::new(err).color(p.danger));
            }

            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let primary = egui::Button::new(
                    RichText::new(app.i18n.t("convertAction"))
                        .color(p.on_signal)
                        .strong(),
                )
                .fill(p.signal);
                if ui.add(primary).clicked() {
                    if app.convert_dlg.output_path.trim().is_empty() {
                        app.convert_dlg.error = Some(app.i18n.t("errChooseOutput").to_owned());
                    } else if app.convert_dlg.encrypt && app.convert_dlg.password.trim().is_empty()
                    {
                        app.convert_dlg.error = Some(app.i18n.t("errEnterAesPassword").to_owned());
                    } else {
                        confirm_opts = Some(ConvertOptions {
                            source_path: source_path.clone(),
                            output_path: PathBuf::from(app.convert_dlg.output_path.trim()),
                            target_format: app.convert_dlg.format,
                            level: app.convert_dlg.level,
                            method: app.convert_dlg.method,
                            source_password: app.archive_password.clone(),
                            target_password: if app.convert_dlg.encrypt && supports_aes {
                                Some(app.convert_dlg.password.clone())
                            } else {
                                None
                            },
                            threads: app
                                .convert_dlg
                                .threads
                                .trim()
                                .parse::<usize>()
                                .unwrap_or(0)
                                .min(64),
                            split_size_bytes: app
                                .convert_dlg
                                .split
                                .resolve_bytes(&app.convert_dlg.custom_split_mb),
                            solid: app.convert_dlg.format == ArchiveFormat::SevenZ
                                && app.convert_dlg.solid,
                        });
                    }
                }
                if ui.button(app.i18n.t("cancel")).clicked() {
                    app.convert_dlg.open = false;
                }
            });
        });

    if !open {
        app.convert_dlg.open = false;
    }
    if let Some(opts) = confirm_opts {
        app.convert_dlg.open = false;
        app.start_convert(ctx, opts);
    }
}

fn show_extract_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.extract_dlg.open {
        return;
    }
    let Some(archive_path) = app.listing.as_ref().map(|l| l.archive_path.clone()) else {
        app.extract_dlg.open = false;
        return;
    };
    let p = palette(app.prefs.theme);
    let mut open = app.extract_dlg.open;
    let mut run_params: Option<(ExtractTarget, bool, Option<String>)> = None;

    egui::Window::new(app.i18n.t("extractArchiveTitle"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(430.0)
        .show(ctx, |ui| {
            let desc = if !app.selected_paths.is_empty() {
                app.i18n.tf(
                    "extractingSelectedDesc",
                    &[("count", app.selected_paths.len().to_string())],
                )
            } else {
                app.i18n
                    .tf("extractingAllDesc", &[("name", path_basename(&archive_path))])
            };
            ui.label(RichText::new(desc).color(p.text_muted).size(12.0));
            ui.add_space(6.0);

            ui.label(app.i18n.t("extractionMode"));
            let mode_text = match app.extract_dlg.mode {
                ExtractModeChoice::Smart => app.i18n.t("extractModeSmart"),
                ExtractModeChoice::Custom => app.i18n.t("extractModeCustom"),
                ExtractModeChoice::ToFolder => app.i18n.t("extractModeToFolder"),
                ExtractModeChoice::Here => app.i18n.t("extractModeHere"),
            };
            egui::ComboBox::from_id_salt("extract_mode_cb")
                .width(390.0)
                .selected_text(mode_text)
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut app.extract_dlg.mode,
                        ExtractModeChoice::Smart,
                        app.i18n.t("extractModeSmart"),
                    );
                    ui.selectable_value(
                        &mut app.extract_dlg.mode,
                        ExtractModeChoice::Custom,
                        app.i18n.t("extractModeCustom"),
                    );
                    ui.selectable_value(
                        &mut app.extract_dlg.mode,
                        ExtractModeChoice::ToFolder,
                        app.i18n.t("extractModeToFolder"),
                    );
                    ui.selectable_value(
                        &mut app.extract_dlg.mode,
                        ExtractModeChoice::Here,
                        app.i18n.t("extractModeHere"),
                    );
                });

            if app.extract_dlg.mode == ExtractModeChoice::Custom {
                ui.add_space(4.0);
                ui.label(app.i18n.t("destinationFolder"));
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.extract_dlg.custom_dir)
                            .desired_width(310.0),
                    );
                    if ui.button(app.i18n.t("browse")).clicked() {
                        if let Some(dir) = rfd::FileDialog::new()
                            .set_title(app.i18n.t("extractFilesToTitle"))
                            .pick_folder()
                        {
                            app.extract_dlg.custom_dir = dir.to_string_lossy().into_owned();
                        }
                    }
                });
            }

            ui.add_space(4.0);
            ui.label(app.i18n.t("passwordIfEncrypted"));
            ui.add(
                egui::TextEdit::singleline(&mut app.extract_dlg.password)
                    .password(true)
                    .desired_width(390.0)
                    .hint_text(app.i18n.t("leaveBlankUnencrypted")),
            );
            ui.add_space(4.0);
            ui.checkbox(&mut app.extract_dlg.overwrite, app.i18n.t("overwriteExisting"));

            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let primary = egui::Button::new(
                    RichText::new(app.i18n.t("extractFiles"))
                        .color(p.on_signal)
                        .strong(),
                )
                .fill(p.signal);
                if ui.add(primary).clicked() {
                    let target = match app.extract_dlg.mode {
                        ExtractModeChoice::Smart => ExtractTarget::Smart,
                        ExtractModeChoice::Here => ExtractTarget::Here,
                        ExtractModeChoice::ToFolder => ExtractTarget::ToFolder,
                        ExtractModeChoice::Custom => {
                            ExtractTarget::Custom(PathBuf::from(app.extract_dlg.custom_dir.trim()))
                        }
                    };
                    let pw = if app.extract_dlg.password.is_empty() {
                        app.archive_password.clone()
                    } else {
                        Some(app.extract_dlg.password.clone())
                    };
                    run_params = Some((target, app.extract_dlg.overwrite, pw));
                }
                if ui.button(app.i18n.t("cancel")).clicked() {
                    app.extract_dlg.open = false;
                }
            });
        });

    if !open {
        app.extract_dlg.open = false;
    }
    if let Some((target, overwrite, pw)) = run_params {
        app.extract_dlg.open = false;
        let selected: Vec<String> = app.selected_paths.iter().cloned().collect();
        app.start_extract(ctx, archive_path, target, overwrite, pw, selected);
    }
}

fn show_settings_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.settings_dlg.open {
        return;
    }
    let p = palette(app.prefs.theme);
    let mut open = app.settings_dlg.open;

    egui::Window::new(app.i18n.t("settings"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(580.0)
        .max_height(640.0)
        .show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                // 1. 11-Theme Swatch Gallery (Default: Rust Forge + 10 curated themes)
                ui.label(
                    RichText::new(format!("{} ({})", app.i18n.t("colorTheme"), THEMES.len()))
                        .strong(),
                );
                ui.add_space(4.0);
                egui::Grid::new("settings_theme_grid")
                    .num_columns(4)
                    .spacing([6.0, 6.0])
                    .show(ui, |ui| {
                        for (idx, theme) in THEMES.iter().enumerate() {
                            let active = app.prefs.theme == theme.id;
                            let stroke = if active {
                                Stroke::new(2.0_f32, p.signal)
                            } else {
                                Stroke::new(1.0_f32, p.line)
                            };
                            let frame_res = egui::Frame::NONE
                                .fill(theme.surface)
                                .stroke(stroke)
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(egui::Margin::same(6))
                                .show(ui, |ui| {
                                    ui.set_min_width(118.0);
                                    ui.horizontal(|ui| {
                                        let (rect, _) = ui.allocate_exact_size(
                                            Vec2::new(14.0, 14.0),
                                            egui::Sense::hover(),
                                        );
                                        ui.painter().rect_filled(
                                            rect,
                                            CornerRadius::same(2),
                                            theme.signal,
                                        );
                                        let label = if theme.is_featured {
                                            format!("{} ★", theme.name)
                                        } else {
                                            theme.name.to_owned()
                                        };
                                        ui.label(
                                            RichText::new(label)
                                                .color(theme.text)
                                                .size(11.5)
                                                .strong(),
                                        );
                                    });
                                });
                            if frame_res
                                .response
                                .interact(egui::Sense::click())
                                .clicked()
                            {
                                app.prefs.theme = theme.id;
                                app.prefs.save();
                            }
                            if (idx + 1) % 4 == 0 {
                                ui.end_row();
                            }
                        }
                    });

                ui.add_space(8.0);

                // 2. Density & Language (31 Languages + OS Auto)
                egui::Grid::new("settings_lang_density")
                    .num_columns(2)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new(app.i18n.t("listDensity")).strong());
                        ui.label(RichText::new(app.i18n.t("languageLabel")).strong());
                        ui.end_row();

                        let dens_lbl = match app.prefs.density {
                            DensityMode::Compact => app.i18n.t("densityCompact"),
                            DensityMode::Standard => app.i18n.t("densityStandard"),
                            DensityMode::Comfortable => app.i18n.t("densityComfortable"),
                        };
                        let prev_dens = app.prefs.density;
                        egui::ComboBox::from_id_salt("settings_density")
                            .width(240.0)
                            .selected_text(dens_lbl)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut app.prefs.density,
                                    DensityMode::Compact,
                                    app.i18n.t("densityCompact"),
                                );
                                ui.selectable_value(
                                    &mut app.prefs.density,
                                    DensityMode::Standard,
                                    app.i18n.t("densityStandard"),
                                );
                                ui.selectable_value(
                                    &mut app.prefs.density,
                                    DensityMode::Comfortable,
                                    app.i18n.t("densityComfortable"),
                                );
                            });
                        if app.prefs.density != prev_dens {
                            app.prefs.save();
                        }

                        let detected = language_meta(app.i18n.system_lang);
                        let cur_lang_lbl = if app.prefs.language == "auto" {
                            app.i18n
                                .tf("languageAuto", &[("lang", detected.native_name.to_owned())])
                        } else {
                            let m = language_meta(&app.prefs.language);
                            format!("{} — {}", m.native_name, m.english_name)
                        };
                        let prev_lang = app.prefs.language.clone();
                        egui::ComboBox::from_id_salt("settings_language")
                            .width(260.0)
                            .selected_text(cur_lang_lbl)
                            .show_ui(ui, |ui| {
                                let auto_lbl = app.i18n.tf(
                                    "languageAuto",
                                    &[("lang", detected.native_name.to_owned())],
                                );
                                ui.selectable_value(
                                    &mut app.prefs.language,
                                    "auto".to_owned(),
                                    auto_lbl,
                                );
                                for lang in LANGUAGES {
                                    let lbl = if lang.native_name == lang.english_name {
                                        lang.native_name.to_owned()
                                    } else {
                                        format!("{} — {}", lang.native_name, lang.english_name)
                                    };
                                    ui.selectable_value(
                                        &mut app.prefs.language,
                                        lang.code.to_owned(),
                                        lbl,
                                    );
                                }
                            });
                        if app.prefs.language != prev_lang {
                            app.i18n.set_setting(&app.prefs.language);
                            app.prefs.save();
                            if app.settings_dlg.ctx_status.supported
                                && app.settings_dlg.ctx_status.enabled
                            {
                                if let Ok(st) = context_menu::set_enabled(
                                    true,
                                    Some(app.i18n.context_menu_labels()),
                                ) {
                                    app.settings_dlg.ctx_status = st;
                                }
                            }
                        }
                        ui.end_row();
                    });

                ui.separator();

                // 3. Compression Settings (Auto vs Custom + Ultra + Solid 7z)
                ui.label(RichText::new(app.i18n.t("compressionSettings")).strong());
                ui.label(
                    RichText::new(app.i18n.t("compressionSettingsDesc"))
                        .color(p.text_subtle)
                        .size(11.5),
                );
                ui.add_space(4.0);

                let prev_mode = app.prefs.compression.mode;
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut app.prefs.compression.mode,
                        CompressionMode::Auto,
                        format!(
                            "{} — {}",
                            app.i18n.t("compressionModeAuto"),
                            app.i18n.t("compressionModeAutoDesc")
                        ),
                    );
                });
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut app.prefs.compression.mode,
                        CompressionMode::Custom,
                        format!(
                            "{} — {}",
                            app.i18n.t("compressionModeCustom"),
                            app.i18n.t("compressionModeCustomDesc")
                        ),
                    );
                });
                if app.prefs.compression.mode != prev_mode {
                    app.prefs.save();
                }

                if app.prefs.compression.mode == CompressionMode::Custom {
                    ui.add_space(4.0);
                    egui::Frame::group(ui.style())
                        .fill(p.surface)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .corner_radius(CornerRadius::same(4))
                        .show(ui, |ui| {
                            let mut changed = false;
                            egui::Grid::new("pref_comp_grid")
                                .num_columns(3)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label(app.i18n.t("defaultFormat"));
                                    ui.label(app.i18n.t("defaultMethod"));
                                    ui.label(app.i18n.t("defaultLevel"));
                                    ui.end_row();

                                    let old_f = app.prefs.compression.format;
                                    egui::ComboBox::from_id_salt("pref_fmt_cb")
                                        .width(155.0)
                                        .selected_text(app.prefs.compression.format.label())
                                        .show_ui(ui, |ui| {
                                            for &(fmt, lbl) in CONVERTIBLE_FORMATS {
                                                ui.selectable_value(
                                                    &mut app.prefs.compression.format,
                                                    fmt,
                                                    lbl,
                                                );
                                            }
                                        });
                                    if app.prefs.compression.format != old_f {
                                        let allowed =
                                            methods_for_format(app.prefs.compression.format);
                                        if !allowed.contains(&app.prefs.compression.method) {
                                            app.prefs.compression.method = allowed[0];
                                        }
                                        if app.prefs.compression.format != ArchiveFormat::SevenZ {
                                            app.prefs.compression.solid = false;
                                        }
                                        changed = true;
                                    }

                                    let old_m = app.prefs.compression.method;
                                    let allowed =
                                        methods_for_format(app.prefs.compression.format);
                                    egui::ComboBox::from_id_salt("pref_method_cb")
                                        .width(160.0)
                                        .selected_text(method_label(
                                            &app.i18n,
                                            app.prefs.compression.method,
                                        ))
                                        .show_ui(ui, |ui| {
                                            for &m in allowed {
                                                ui.selectable_value(
                                                    &mut app.prefs.compression.method,
                                                    m,
                                                    method_label(&app.i18n, m),
                                                );
                                            }
                                        });
                                    if app.prefs.compression.method != old_m {
                                        changed = true;
                                    }

                                    let old_l = app.prefs.compression.level;
                                    egui::ComboBox::from_id_salt("pref_level_cb")
                                        .width(155.0)
                                        .selected_text(level_label(
                                            &app.i18n,
                                            app.prefs.compression.level,
                                        ))
                                        .show_ui(ui, |ui| {
                                            for &l in ALL_LEVELS {
                                                ui.selectable_value(
                                                    &mut app.prefs.compression.level,
                                                    l,
                                                    level_label(&app.i18n, l),
                                                );
                                            }
                                        });
                                    if app.prefs.compression.level != old_l {
                                        changed = true;
                                    }
                                    ui.end_row();
                                });

                            ui.horizontal(|ui| {
                                if app.prefs.compression.format == ArchiveFormat::SevenZ {
                                    if ui
                                        .checkbox(
                                            &mut app.prefs.compression.solid,
                                            app.i18n.t("solidArchive"),
                                        )
                                        .changed()
                                    {
                                        changed = true;
                                    }
                                }
                                ui.label(app.i18n.t("workerThreads"));
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut app.prefs.compression.threads)
                                            .range(0..=64),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                                ui.label(
                                    RichText::new("(0 = Auto)")
                                        .color(p.text_subtle)
                                        .size(11.0),
                                );
                            });
                            if changed {
                                app.prefs.save();
                            }
                        });
                }

                ui.separator();

                // 4. Windows Explorer Context Menu & Win11 Direct Menu
                let mut ctx_enabled = app.settings_dlg.ctx_status.enabled;
                if ui
                    .add_enabled(
                        app.settings_dlg.ctx_status.supported,
                        egui::Checkbox::new(&mut ctx_enabled, app.i18n.t("explorerContextMenu")),
                    )
                    .changed()
                {
                    match context_menu::set_enabled(
                        ctx_enabled,
                        Some(app.i18n.context_menu_labels()),
                    ) {
                        Ok(st) => {
                            app.settings_dlg.ctx_status = st;
                            app.settings_dlg.ctx_error = None;
                        }
                        Err(e) => app.settings_dlg.ctx_error = Some(e),
                    }
                }
                ui.label(
                    RichText::new(app.i18n.t("explorerContextMenuDesc"))
                        .color(p.text_subtle)
                        .size(11.0),
                );

                let mut win11_direct = app.settings_dlg.ctx_status.win11_classic_menu;
                if ui
                    .add_enabled(
                        app.settings_dlg.ctx_status.supported,
                        egui::Checkbox::new(&mut win11_direct, app.i18n.t("win11DirectMenu")),
                    )
                    .changed()
                {
                    match context_menu::set_win11_classic_menu(win11_direct) {
                        Ok(st) => {
                            app.settings_dlg.ctx_status = st;
                            app.settings_dlg.ctx_error = None;
                        }
                        Err(e) => app.settings_dlg.ctx_error = Some(e),
                    }
                }
                if let Some(ref e) = app.settings_dlg.ctx_error {
                    ui.label(RichText::new(e).color(p.danger).size(11.5));
                }

                ui.separator();

                // 5. Windows Default App & File Associations (.rar, .zip, .7z, ...)
                ui.label(RichText::new(app.i18n.t("fileAssociations")).strong());
                ui.label(
                    RichText::new(app.i18n.t("fileAssociationsDesc"))
                        .color(p.text_subtle)
                        .size(11.0),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for &ext in ALL_ARCHIVE_EXTS {
                        let mut active = app.settings_dlg.selected_exts.contains(ext);
                        if ui.selectable_label(active, ext).clicked() {
                            active = !active;
                            app.settings_dlg.assoc_saved = false;
                            if active {
                                app.settings_dlg.selected_exts.insert(ext.to_owned());
                            } else {
                                app.settings_dlg.selected_exts.remove(ext);
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            app.settings_dlg.fa_status.supported,
                            egui::Button::new(app.i18n.t("applyAssociations")),
                        )
                        .clicked()
                    {
                        let list: Vec<String> =
                            app.settings_dlg.selected_exts.iter().cloned().collect();
                        match file_assoc::set_associations(&list) {
                            Ok(st) => {
                                app.settings_dlg.fa_status = st;
                                app.settings_dlg.assoc_saved = true;
                                app.settings_dlg.assoc_error = None;
                            }
                            Err(e) => app.settings_dlg.assoc_error = Some(e),
                        }
                    }
                    if ui
                        .add_enabled(
                            app.settings_dlg.fa_status.supported,
                            egui::Button::new(app.i18n.t("openWindowsDefaultApps")),
                        )
                        .clicked()
                    {
                        let _ = file_assoc::open_default_apps_settings();
                    }
                    if app.settings_dlg.assoc_saved {
                        ui.label(
                            RichText::new(app.i18n.t("associationsSaved"))
                                .color(p.synced)
                                .size(11.5),
                        );
                    }
                });
                if let Some(ref e) = app.settings_dlg.assoc_error {
                    ui.label(RichText::new(e).color(p.danger).size(11.5));
                }

                ui.separator();

                // 6. GitHub Releases Auto-Update
                ui.label(RichText::new(app.i18n.t("updates")).strong());
                ui.horizontal(|ui| {
                    if app.update_checking {
                        ui.spinner();
                        ui.label(app.i18n.t("checkingUpdates"));
                    } else if let Some(ref info) = app.update_info.clone() {
                        if info.update_available {
                            ui.label(
                                RichText::new(app.i18n.tf(
                                    "newVersionAvailable",
                                    &[
                                        ("latest", info.latest_version.clone()),
                                        ("current", info.current_version.clone()),
                                    ],
                                ))
                                .color(p.signal)
                                .strong(),
                            );
                        } else {
                            ui.label(
                                RichText::new(app.i18n.tf(
                                    "upToDate",
                                    &[("current", info.current_version.clone())],
                                ))
                                .color(p.synced),
                            );
                        }
                    } else {
                        ui.label(
                            RichText::new(app.i18n.tf(
                                "currentVersion",
                                &[("current", env!("CARGO_PKG_VERSION").to_owned())],
                            ))
                            .color(p.text_muted),
                        );
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !app.update_checking && !app.update_installing,
                            egui::Button::new(if app.update_checking {
                                app.i18n.t("checkingEllipsis")
                            } else {
                                app.i18n.t("checkNow")
                            }),
                        )
                        .clicked()
                    {
                        app.check_updates_background(ctx, false);
                    }
                    if let Some(ref info) = app.update_info.clone() {
                        if info.update_available {
                            if ui
                                .add_enabled(
                                    !app.update_installing,
                                    egui::Button::new(
                                        RichText::new(if app.update_installing {
                                            app.i18n.t("updatingEllipsis")
                                        } else {
                                            app.i18n.t("updateNow")
                                        })
                                        .color(p.on_signal)
                                        .strong(),
                                    )
                                    .fill(p.signal),
                                )
                                .clicked()
                            {
                                app.install_update_now(ctx);
                            }
                        }
                    }
                });
                if let Some(ref e) = app.update_error {
                    ui.label(RichText::new(e).color(p.danger).size(11.5));
                }

                ui.separator();

                // 7. About
                ui.horizontal(|ui| {
                    ui.label(RichText::new(app.i18n.t("aboutRustRAR")).strong());
                    ui.label(
                        RichText::new(app.i18n.tf(
                            "aboutOfflineDesc",
                            &[("version", env!("CARGO_PKG_VERSION").to_owned())],
                        ))
                        .color(p.text_subtle)
                        .size(11.5),
                    );
                });
            });

            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(app.i18n.t("done")).clicked() {
                    app.settings_dlg.open = false;
                }
            });
        });

    if !open {
        app.settings_dlg.open = false;
    }
}

fn show_diff_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.diff_dlg.open {
        return;
    }
    let p = palette(app.prefs.theme);
    let mut open = app.diff_dlg.open;
    let mut trigger_run = false;

    egui::Window::new(app.i18n.t("compareArchives"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_size([680.0, 460.0])
        .show(ctx, |ui| {
            ui.label(
                RichText::new(app.i18n.t("diffArchivesDesc"))
                    .color(p.text_muted)
                    .size(12.0),
            );
            ui.add_space(4.0);
            egui::Grid::new("diff_pick_grid")
                .num_columns(3)
                .spacing([6.0, 4.0])
                .show(ui, |ui| {
                    ui.label(app.i18n.t("diffLeftArchive"));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.diff_dlg.left_path)
                            .desired_width(420.0),
                    );
                    if ui.button(app.i18n.t("browse")).clicked() {
                        if let Some(f) = pick_archive_file(
                            app.i18n.t("openArchive"),
                            app.i18n.t("archivesFilterName"),
                        ) {
                            app.diff_dlg.left_path = f.to_string_lossy().into_owned();
                        }
                    }
                    ui.end_row();

                    ui.label(app.i18n.t("diffRightArchive"));
                    ui.add(
                        egui::TextEdit::singleline(&mut app.diff_dlg.right_path)
                            .desired_width(420.0),
                    );
                    if ui.button(app.i18n.t("browse")).clicked() {
                        if let Some(f) = pick_archive_file(
                            app.i18n.t("openArchive"),
                            app.i18n.t("archivesFilterName"),
                        ) {
                            app.diff_dlg.right_path = f.to_string_lossy().into_owned();
                        }
                    }
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let lbl = if app.diff_dlg.loading {
                    app.i18n.t("diffComparing")
                } else {
                    app.i18n.t("diffRunAction")
                };
                if ui
                    .add_enabled(
                        !app.diff_dlg.loading,
                        egui::Button::new(RichText::new(lbl).color(p.on_signal).strong())
                            .fill(p.signal),
                    )
                    .clicked()
                {
                    trigger_run = true;
                }
                if let Some(ref rep) = app.diff_dlg.report {
                    ui.selectable_value(
                        &mut app.diff_dlg.filter,
                        None,
                        format!("{} ({})", app.i18n.t("filterAll"), rep.entries.len()),
                    );
                    ui.selectable_value(
                        &mut app.diff_dlg.filter,
                        Some(DiffStatus::Added),
                        format!("+{} {}", rep.added_count, app.i18n.t("diffAdded")),
                    );
                    ui.selectable_value(
                        &mut app.diff_dlg.filter,
                        Some(DiffStatus::Removed),
                        format!("-{} {}", rep.removed_count, app.i18n.t("diffRemoved")),
                    );
                    ui.selectable_value(
                        &mut app.diff_dlg.filter,
                        Some(DiffStatus::Modified),
                        format!("~{} {}", rep.modified_count, app.i18n.t("diffModified")),
                    );
                }
            });

            if let Some(ref err) = app.diff_dlg.error {
                ui.label(RichText::new(err).color(p.danger));
            }

            if let Some(ref rep) = app.diff_dlg.report {
                ui.separator();
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    egui::Grid::new("diff_results_grid")
                        .num_columns(5)
                        .striped(true)
                        .spacing([10.0, 3.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new(app.i18n.t("diffStatusCol")).strong());
                            ui.label(RichText::new(app.i18n.t("colName")).strong());
                            ui.label(RichText::new(app.i18n.t("diffLeftSize")).strong());
                            ui.label(RichText::new(app.i18n.t("diffRightSize")).strong());
                            ui.label(RichText::new(app.i18n.t("diffDelta")).strong());
                            ui.end_row();

                            for e in rep
                                .entries
                                .iter()
                                .filter(|e| app.diff_dlg.filter.is_none_or(|f| f == e.status))
                            {
                                let (st_lbl, st_col) = match e.status {
                                    DiffStatus::Added => (app.i18n.t("diffAdded"), p.synced),
                                    DiffStatus::Removed => (app.i18n.t("diffRemoved"), p.danger),
                                    DiffStatus::Modified => (app.i18n.t("diffModified"), p.warn),
                                    DiffStatus::Unchanged => {
                                        (app.i18n.t("diffUnchanged"), p.text_subtle)
                                    }
                                };
                                ui.label(RichText::new(st_lbl).color(st_col).strong());
                                ui.label(RichText::new(&e.path).monospace().size(11.5));
                                ui.label(
                                    e.left_size.map(format_bytes).unwrap_or_else(|| "-".to_owned()),
                                );
                                ui.label(
                                    e.right_size
                                        .map(format_bytes)
                                        .unwrap_or_else(|| "-".to_owned()),
                                );
                                let delta = if e.size_delta == 0 {
                                    "0 B".to_owned()
                                } else if e.size_delta > 0 {
                                    format!("+{}", format_bytes(e.size_delta as u64))
                                } else {
                                    format!("-{}", format_bytes(e.size_delta.unsigned_abs()))
                                };
                                ui.label(RichText::new(delta).monospace());
                                ui.end_row();
                            }
                        });
                });
            }
        });

    if !open {
        app.diff_dlg.open = false;
    }
    if trigger_run {
        app.run_diff(ctx);
    }
}

fn show_benchmark_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.bench_dlg.open {
        return;
    }
    let p = palette(app.prefs.theme);
    let mut open = app.bench_dlg.open;
    let mut trigger_run = false;

    egui::Window::new(app.i18n.t("quickBenchmark"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_size([660.0, 400.0])
        .show(ctx, |ui| {
            ui.label(
                RichText::new(app.i18n.t("benchmarkDesc"))
                    .color(p.text_muted)
                    .size(12.0),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(app.i18n.t("addFiles")).clicked() {
                    if let Some(files) = rfd::FileDialog::new()
                        .set_title(app.i18n.t("selectFilesToCompress"))
                        .pick_files()
                    {
                        for f in files {
                            if !app.bench_dlg.inputs.contains(&f) {
                                app.bench_dlg.inputs.push(f);
                            }
                        }
                    }
                }
                if ui.button(app.i18n.t("addFolders")).clicked() {
                    if let Some(dirs) = rfd::FileDialog::new()
                        .set_title(app.i18n.t("selectFoldersToCompress"))
                        .pick_folders()
                    {
                        for d in dirs {
                            if !app.bench_dlg.inputs.contains(&d) {
                                app.bench_dlg.inputs.push(d);
                            }
                        }
                    }
                }
                if !app.bench_dlg.inputs.is_empty() && ui.button(app.i18n.t("clearFilter")).clicked()
                {
                    app.bench_dlg.inputs.clear();
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let lbl = if app.bench_dlg.running {
                        app.i18n.t("benchmarkRunning")
                    } else {
                        app.i18n.t("benchmarkRunAction")
                    };
                    if ui
                        .add_enabled(
                            !app.bench_dlg.running && !app.bench_dlg.inputs.is_empty(),
                            egui::Button::new(RichText::new(lbl).color(p.on_signal).strong())
                                .fill(p.signal),
                        )
                        .clicked()
                    {
                        trigger_run = true;
                    }
                    egui::ComboBox::from_id_salt("bench_level")
                        .width(140.0)
                        .selected_text(level_label(&app.i18n, app.bench_dlg.level))
                        .show_ui(ui, |ui| {
                            for &l in &[
                                CompressionLevel::Fast,
                                CompressionLevel::Normal,
                                CompressionLevel::Maximum,
                                CompressionLevel::Ultra,
                            ] {
                                ui.selectable_value(
                                    &mut app.bench_dlg.level,
                                    l,
                                    level_label(&app.i18n, l),
                                );
                            }
                        });
                });
            });

            if !app.bench_dlg.inputs.is_empty() {
                ui.label(
                    RichText::new(
                        app.bench_dlg
                            .inputs
                            .iter()
                            .map(|x| path_basename(x))
                            .collect::<Vec<_>>()
                            .join(", "),
                    )
                    .monospace()
                    .size(11.5)
                    .color(p.text_subtle),
                );
            }
            if let Some(ref e) = app.bench_dlg.error {
                ui.label(RichText::new(e).color(p.danger));
            }

            if let Some(ref rep) = app.bench_dlg.report {
                ui.separator();
                ui.label(app.i18n.tf(
                    "benchmarkSummary",
                    &[
                        ("files", rep.file_count.to_string()),
                        ("size", format_bytes(rep.original_bytes)),
                    ],
                ));
                ui.add_space(4.0);
                egui::Grid::new("bench_res_grid")
                    .num_columns(6)
                    .striped(true)
                    .spacing([12.0, 5.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new(app.i18n.t("colMethod")).strong());
                        ui.label(RichText::new(app.i18n.t("colPacked")).strong());
                        ui.label(RichText::new(app.i18n.t("colRatio")).strong());
                        ui.label(RichText::new(app.i18n.t("benchmarkTimeCol")).strong());
                        ui.label(RichText::new(app.i18n.t("speed")).strong());
                        ui.label(RichText::new(app.i18n.t("benchmarkWinnerCol")).strong());
                        ui.end_row();

                        for r in &rep.results {
                            ui.label(RichText::new(&r.label).strong());
                            if let Some(ref e) = r.error {
                                ui.label(RichText::new(e).color(p.danger));
                                ui.label("-");
                                ui.label("-");
                                ui.label("-");
                                ui.label("-");
                            } else {
                                ui.label(RichText::new(format_bytes(r.compressed_bytes)).monospace());
                                ui.label(format!("{:.1}%", r.ratio_percent));
                                ui.label(format!("{} ms", r.elapsed_ms));
                                ui.label(format!("{:.1} MB/s", r.speed_mb_s));
                                ui.horizontal(|ui| {
                                    if r.is_fastest {
                                        ui.label(
                                            RichText::new(app.i18n.t("benchmarkFastest"))
                                                .color(p.signal)
                                                .strong(),
                                        );
                                    }
                                    if r.is_smallest {
                                        ui.label(
                                            RichText::new(app.i18n.t("benchmarkSmallest"))
                                                .color(p.synced)
                                                .strong(),
                                        );
                                    }
                                });
                            }
                            ui.end_row();
                        }
                    });
            }
        });

    if !open {
        app.bench_dlg.open = false;
    }
    if trigger_run {
        app.run_benchmark(ctx);
    }
}

fn show_comment_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.comment_dlg.open {
        return;
    }
    let Some(archive_path) = app.listing.as_ref().map(|l| l.archive_path.clone()) else {
        app.comment_dlg.open = false;
        return;
    };
    let editable = app.archive_comment.as_ref().is_some_and(|c| c.editable);
    let p = palette(app.prefs.theme);
    let mut open = app.comment_dlg.open;

    egui::Window::new(app.i18n.t("archiveCommentTitle"))
        .open(&mut open)
        .collapsible(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(480.0)
        .show(ctx, |ui| {
            let desc = if editable {
                app.i18n
                    .tf("archiveCommentEditDesc", &[("name", path_basename(&archive_path))])
            } else {
                app.i18n.tf(
                    "archiveCommentReadonlyDesc",
                    &[("name", path_basename(&archive_path))],
                )
            };
            ui.label(RichText::new(desc).color(p.text_muted).size(12.0));
            ui.add_space(4.0);
            ui.add_enabled(
                editable,
                egui::TextEdit::multiline(&mut app.comment_dlg.draft)
                    .desired_width(450.0)
                    .desired_rows(7)
                    .code_editor(),
            );
            if let Some(ref e) = app.comment_dlg.error {
                ui.label(RichText::new(e).color(p.danger));
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if editable {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(app.i18n.t("saveComment"))
                                    .color(p.on_signal)
                                    .strong(),
                            )
                            .fill(p.signal),
                        )
                        .clicked()
                    {
                        match set_archive_comment(&archive_path, &app.comment_dlg.draft) {
                            Ok(info) => {
                                app.archive_comment = Some(info);
                                app.comment_dlg.open = false;
                            }
                            Err(e) => app.comment_dlg.error = Some(e.to_string()),
                        }
                    }
                }
                if ui.button(app.i18n.t("close")).clicked() {
                    app.comment_dlg.open = false;
                }
            });
        });

    if !open {
        app.comment_dlg.open = false;
    }
}

fn show_rename_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.rename_dlg.open {
        return;
    }
    let p = palette(app.prefs.theme);
    let mut open = app.rename_dlg.open;
    let mut do_rename: Option<(String, String)> = None;

    egui::Window::new(app.i18n.t("renameEntryTitle"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(420.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(app.i18n.t("renameEntryDesc"))
                    .color(p.text_muted)
                    .size(12.0),
            );
            ui.add_space(4.0);
            ui.label(app.i18n.t("newPathLabel"));
            let resp = ui.add(
                egui::TextEdit::singleline(&mut app.rename_dlg.new_path).desired_width(390.0),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clicked = ui
                    .add(
                        egui::Button::new(
                            RichText::new(app.i18n.t("renameAction"))
                                .color(p.on_signal)
                                .strong(),
                        )
                        .fill(p.signal),
                    )
                    .clicked();
                if clicked || enter {
                    let trimmed = app.rename_dlg.new_path.trim().to_owned();
                    if !trimmed.is_empty() && trimmed != app.rename_dlg.old_path {
                        do_rename = Some((app.rename_dlg.old_path.clone(), trimmed));
                    } else {
                        app.rename_dlg.open = false;
                    }
                }
                if ui.button(app.i18n.t("cancel")).clicked() {
                    app.rename_dlg.open = false;
                }
            });
        });

    if !open {
        app.rename_dlg.open = false;
    }
    if let Some((old, new)) = do_rename {
        app.rename_dlg.open = false;
        let lbl = format!("{old} -> {new}");
        app.start_edit(ctx, Vec::new(), Vec::new(), vec![(old, new)], lbl);
    }
}

fn show_delete_confirm_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.delete_confirm_open {
        return;
    }
    let Some(arch_name) = app.listing.as_ref().map(|l| path_basename(&l.archive_path)) else {
        app.delete_confirm_open = false;
        return;
    };
    let p = palette(app.prefs.theme);
    let mut open = app.delete_confirm_open;
    let mut confirmed = false;

    egui::Window::new(app.i18n.t("deleteConfirmTitle"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(400.0)
        .show(ctx, |ui| {
            ui.label(app.i18n.tf(
                "deleteConfirmDesc",
                &[
                    ("count", app.selected_paths.len().to_string()),
                    ("name", arch_name),
                ],
            ));
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(app.i18n.t("deleteAction"))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(p.danger),
                    )
                    .clicked()
                {
                    confirmed = true;
                }
                if ui.button(app.i18n.t("cancel")).clicked() {
                    app.delete_confirm_open = false;
                }
            });
        });

    if !open {
        app.delete_confirm_open = false;
    }
    if confirmed {
        app.delete_confirm_open = false;
        let to_del: Vec<String> = app.selected_paths.iter().cloned().collect();
        let lbl = app
            .i18n
            .tf("itemCountLabel", &[("count", to_del.len().to_string())]);
        app.start_edit(ctx, Vec::new(), to_del, Vec::new(), lbl);
    }
}

fn show_password_dialog(app: &mut RustRarApp, ctx: &egui::Context) {
    if !app.pw_dlg.open {
        return;
    }
    let p = palette(app.prefs.theme);
    let mut open = app.pw_dlg.open;
    let mut submitted: Option<(PathBuf, PendingPasswordAction, String)> = None;

    egui::Window::new(app.i18n.t("passwordRequired"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .default_width(380.0)
        .show(ctx, |ui| {
            ui.label(app.i18n.tf(
                "enterPasswordFor",
                &[("name", path_basename(&app.pw_dlg.archive_path))],
            ));
            ui.add_space(4.0);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut app.pw_dlg.password)
                    .password(true)
                    .desired_width(350.0),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if let Some(ref e) = app.pw_dlg.error {
                ui.label(RichText::new(e).color(p.danger));
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let clicked = ui
                    .add(
                        egui::Button::new(
                            RichText::new(app.i18n.t("unlockArchive"))
                                .color(p.on_signal)
                                .strong(),
                        )
                        .fill(p.signal),
                    )
                    .clicked();
                if clicked || enter {
                    submitted = Some((
                        app.pw_dlg.archive_path.clone(),
                        app.pw_dlg.action,
                        app.pw_dlg.password.clone(),
                    ));
                }
                if ui.button(app.i18n.t("cancel")).clicked() {
                    app.pw_dlg.open = false;
                }
            });
        });

    if !open {
        app.pw_dlg.open = false;
    }
    if let Some((arch, action, pw)) = submitted {
        app.pw_dlg.open = false;
        match action {
            PendingPasswordAction::Open => app.open_archive(arch, Some(pw), true),
            PendingPasswordAction::ExtractFolder => {
                app.start_extract(ctx, arch, ExtractTarget::ToFolder, true, Some(pw), Vec::new());
            }
            PendingPasswordAction::ExtractHere => {
                app.start_extract(ctx, arch, ExtractTarget::Here, true, Some(pw), Vec::new());
            }
            PendingPasswordAction::ExtractSmart => {
                app.start_extract(ctx, arch, ExtractTarget::Smart, true, Some(pw), Vec::new());
            }
        }
    }
}

pub fn show_operation_panel(app: &mut RustRarApp, ui: &mut egui::Ui, standalone: bool) {
    let p = palette(app.prefs.theme);

    if let Some(ref job) = app.active_job {
        let prog = job.tracker.snapshot();
        let paused = job.cancel.is_paused();
        ui.label(
            RichText::new(format!("{} — {}", job.source_label, job.dest_label))
                .strong()
                .size(13.0),
        );
        ui.add_space(6.0);
        ui.add(
            egui::ProgressBar::new((prog.percent / 100.0) as f32)
                .text(format!("{:.0}%", prog.percent))
                .fill(p.signal),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(&prog.current_file)
                .monospace()
                .size(11.5)
                .color(p.text_muted),
        );
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} / {}",
                format_bytes(prog.bytes_done),
                format_bytes(prog.bytes_total)
            ));
            ui.separator();
            ui.label(format!("{:.1} MB/s", prog.speed_mb_s));
            if let Some(eta) = prog.eta_ms {
                ui.separator();
                ui.label(format!("ETA {:.1}s", eta as f64 / 1000.0));
            }
        });
        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(RichText::new(app.i18n.t("cancel")).color(Color32::WHITE))
                        .fill(p.danger),
                )
                .clicked()
            {
                job.cancel.cancel();
            }
            let pause_lbl = if paused {
                app.i18n.t("resume")
            } else {
                app.i18n.t("pause")
            };
            if ui.button(pause_lbl).clicked() {
                if paused {
                    job.cancel.resume();
                    job.tracker.set_paused(false);
                } else {
                    job.cancel.pause();
                    job.tracker.set_paused(true);
                }
            }
        });
    } else if let Some(ref out) = app.last_outcome.clone() {
        if out.ok {
            ui.label(
                RichText::new(app.i18n.t("done"))
                    .color(p.synced)
                    .strong()
                    .size(14.0),
            );
            if let Some(ref s) = out.summary {
                ui.label(format!(
                    "{} ({}) — {} ms ({:.1} MB/s)",
                    s.output_path.display(),
                    format_bytes(s.bytes_processed),
                    s.elapsed_ms,
                    s.average_speed_mb_s
                ));
            } else if let Some(ref ts) = out.test_summary {
                ui.label(format!(
                    "{} — {} files ({}) OK ({} ms)",
                    path_basename(&ts.archive_path),
                    ts.files_tested,
                    format_bytes(ts.bytes_verified),
                    ts.elapsed_ms
                ));
            }
        } else if out.cancelled {
            ui.label(
                RichText::new(app.i18n.t("operationCancelled"))
                    .color(p.warn)
                    .strong(),
            );
        } else {
            ui.label(
                RichText::new(out.error.as_deref().unwrap_or("Error"))
                    .color(p.danger)
                    .strong(),
            );
        }

        ui.add_space(8.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if standalone {
                if ui.button(app.i18n.t("close")).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui.button("RustRAR").clicked() {
                    app.standalone_mode = false;
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                            1200.0, 760.0,
                        )));
                }
            } else if ui.button(app.i18n.t("dismiss")).clicked() {
                app.last_outcome = None;
            }
            if let Some(ref s) = out.summary {
                if ui.button(app.i18n.t("openFolder")).clicked() {
                    win32::open_folder_in_explorer(&s.output_path);
                }
            }
        });
    }
}

fn show_operation_modal(app: &mut RustRarApp, ctx: &egui::Context) {
    if app.active_job.is_none() && app.last_outcome.is_none() {
        return;
    }
    let title = if let Some(ref job) = app.active_job {
        let key = match job.operation.as_str() {
            "create" => "creatingArchive",
            "test" => "testingArchive",
            "convert" => "convertingArchive",
            "edit" => "editingArchive",
            _ => "extractingFrom",
        };
        app.i18n.tf(key, &[("name", job.source_label.clone())])
    } else if let Some(ref out) = app.last_outcome {
        let key = if out.ok {
            "done"
        } else if out.cancelled {
            "operationCancelled"
        } else {
            "operationFailed"
        };
        format!("{} · {}", app.i18n.t(key), out.operation.to_uppercase())
    } else {
        "RustRAR".to_owned()
    };
    egui::Window::new(title)
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-12.0, -32.0))
        .default_width(380.0)
        .show(ctx, |ui| {
            show_operation_panel(app, ui, false);
        });
}
