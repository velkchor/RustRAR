use crate::dialogs;
use crate::prefs::CompressionMode;
use crate::state::{
    format_bytes, is_archive_path, path_basename, pick_archive_file, DiskItem, DisplayArchiveRow,
    EntryFilter, RustRarApp, SortDir, SortField,
};
use crate::theme::{apply_theme, palette, DensityMode, ThemePalette, THEMES};
use crate::win32;
use egui::{
    Align, Color32, CornerRadius, Frame, Key, Layout, Margin, Modifiers, Pos2, Rect, RichText,
    Sense, Stroke, Vec2,
};
use egui_extras::{Column, TableBuilder};
use rustyrar_core::{ArchiveEntry, ExtractTarget, PreviewContent};
use std::path::PathBuf;

impl eframe::App for RustRarApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        self.poll_background_tasks(ctx);

        // Apply egui visuals + native Win32 DWM titlebar tint whenever theme changes
        if self.applied_theme != Some(self.prefs.theme) {
            let p = *palette(self.prefs.theme);
            apply_theme(ctx, self.prefs.theme);
            win32::apply_win32_titlebar_theme(frame, p.frame, p.text, p.line_strong, !p.is_light);
            self.applied_theme = Some(self.prefs.theme);
        }

        // Sync native Win32 window title
        let title = self.window_title();
        if self.last_window_title != title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_window_title = title;
        }

        // Clear expired "Copied" notice
        if let Some((_, until)) = self.copied_notice {
            if ctx.input(|i| i.time) >= until {
                self.copied_notice = None;
            }
        }

        // Standalone compact progress window (launched from Windows Explorer right-click)
        if self.standalone_mode {
            let p = *palette(self.prefs.theme);
            egui::CentralPanel::default()
                .frame(Frame::NONE.fill(p.paper).inner_margin(Margin::same(16)))
                .show(ctx, |ui| {
                    dialogs::show_operation_panel(self, ui, true);
                });
            dialogs::show_all_dialogs(self, ctx);
            if self.active_job.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(50));
            }
            return;
        }

        self.handle_dropped_files(ctx);
        self.handle_shortcuts(ctx);

        let p = *palette(self.prefs.theme);

        // 1. Native Menu Bar
        self.render_menu_bar(ctx, p);

        // 2. Native Archiver Command Ribbon
        self.render_command_ribbon(ctx, p);

        // 3. Explorer Navigation + Breadcrumb Address Bar + Filter
        self.render_address_bar(ctx, p);

        // 4. Segmented Status Bar (bottom)
        self.render_status_bar(ctx, p);

        // 5. Resizable Left Sidebar
        if !self.sidebar_collapsed {
            let resp = egui::SidePanel::left("rustrar_sidebar")
                .resizable(true)
                .default_width(self.prefs.sidebar_width)
                .width_range(160.0..=360.0)
                .frame(
                    Frame::NONE
                        .fill(p.rail)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .inner_margin(Margin::symmetric(8, 8)),
                )
                .show(ctx, |ui| {
                    self.render_sidebar(ui, ctx, p);
                });
            let w = resp.response.rect.width();
            if (w - self.prefs.sidebar_width).abs() > 2.0 {
                self.prefs.sidebar_width = w.clamp(160.0, 360.0);
            }
        }

        // 6. Resizable Right Preview & Hash Inspector Pane
        if self.listing.is_some() && self.preview_open {
            let resp = egui::SidePanel::right("rustrar_preview")
                .resizable(true)
                .default_width(self.prefs.preview_width)
                .width_range(260.0..=600.0)
                .frame(
                    Frame::NONE
                        .fill(p.rail)
                        .stroke(Stroke::new(1.0_f32, p.line))
                        .inner_margin(Margin::symmetric(10, 8)),
                )
                .show(ctx, |ui| {
                    self.render_preview_pane(ui, ctx, p);
                });
            let w = resp.response.rect.width();
            if (w - self.prefs.preview_width).abs() > 2.0 {
                self.prefs.preview_width = w.clamp(260.0, 600.0);
            }
        }

        // 7. Central Full-Bleed Native File Table
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.paper).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                self.render_central_explorer(ui, ctx, p);
            });

        // 8. Native Drag-and-Drop Overlay
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            self.render_drop_overlay(ctx, p);
        }

        // 9. Modals & Operation Progress
        dialogs::show_all_dialogs(self, ctx);

        if self.active_job.is_some()
            || self.preview_loading
            || self.hashes_loading
            || self.diff_dlg.loading
            || self.bench_dlg.running
            || self.update_checking
            || self.update_installing
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.prefs.save();
    }
}

impl RustRarApp {
    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        if dropped.len() == 1 && is_archive_path(&dropped[0]) {
            self.open_archive(dropped[0].clone(), None, true);
        } else if self.can_edit_archive() {
            let label = self.i18n.tf(
                "itemCountLabel",
                &[("count", dropped.len().to_string())],
            );
            self.start_edit(ctx, dropped, Vec::new(), Vec::new(), label);
        } else {
            self.open_create_dialog(dropped);
        }
    }

    fn any_modal_open(&self) -> bool {
        self.create_dlg.open
            || self.convert_dlg.open
            || self.extract_dlg.open
            || self.diff_dlg.open
            || self.bench_dlg.open
            || self.comment_dlg.open
            || self.rename_dlg.open
            || self.delete_confirm_open
            || self.pw_dlg.open
            || self.settings_dlg.open
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.any_modal_open() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.create_dlg.open = false;
                self.convert_dlg.open = false;
                self.extract_dlg.open = false;
                self.diff_dlg.open = false;
                self.bench_dlg.open = false;
                self.comment_dlg.open = false;
                self.rename_dlg.open = false;
                self.delete_confirm_open = false;
                self.pw_dlg.open = false;
                self.settings_dlg.open = false;
            }
            return;
        }

        let typing = ctx.wants_keyboard_input();

        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::O)) {
            if let Some(p) = pick_archive_file(
                self.i18n.t("openArchive"),
                self.i18n.t("archivesFilterName"),
            ) {
                self.open_archive(p, None, true);
            }
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::N)) {
            let inputs = self.selected_disk_paths();
            self.open_create_dialog(inputs);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::F)) {
            self.focus_search_next = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::B)) {
            self.sidebar_collapsed = !self.sidebar_collapsed;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Comma)) {
            self.settings_dlg.open = true;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
            self.go_back();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowRight)) {
            self.go_forward();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowUp)) {
            self.go_up();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5)) {
            self.refresh_view();
        }

        if typing {
            return;
        }

        if ctx.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::A)) {
            self.select_all();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace)) {
            self.go_up();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            if !self.search_query.is_empty() {
                self.search_query.clear();
            } else {
                self.selected_paths.clear();
            }
        }
        if self.listing.is_some() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::E)) {
                self.trigger_smart_extract(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::T)) {
                self.start_test(ctx);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
                self.preview_open = !self.preview_open;
                if self.preview_open && self.preview_entry.is_none() {
                    if let Some(entry) = self.first_selected_archive_entry() {
                        self.load_preview(ctx, entry);
                    }
                }
            }
            if self.can_edit_archive() {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F2)) {
                    if let Some(entry) = self.first_selected_archive_entry() {
                        self.rename_dlg.old_path = entry.path.clone();
                        self.rename_dlg.new_path = entry.path;
                        self.rename_dlg.open = true;
                    }
                }
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
                    && !self.selected_paths.is_empty()
                {
                    self.delete_confirm_open = true;
                }
            }
        }
    }

    fn selected_disk_paths(&self) -> Vec<PathBuf> {
        if self.listing.is_some() {
            return Vec::new();
        }
        self.selected_paths.iter().map(PathBuf::from).collect()
    }

    fn selected_archive_paths(&self) -> Vec<String> {
        if self.listing.is_none() {
            return Vec::new();
        }
        self.selected_paths.iter().cloned().collect()
    }

    fn first_selected_archive_entry(&self) -> Option<ArchiveEntry> {
        let listing = self.listing.as_ref()?;
        let target = self
            .focused_path
            .as_ref()
            .filter(|p| self.selected_paths.contains(*p))
            .or_else(|| self.selected_paths.iter().next())?;
        listing.entries.iter().find(|e| &e.path == target).cloned()
    }

    fn trigger_smart_extract(&mut self, ctx: &egui::Context) {
        if let Some(ref l) = self.listing {
            let arch = l.archive_path.clone();
            let pw = self.archive_password.clone();
            let sel = self.selected_archive_paths();
            self.start_extract(ctx, arch, ExtractTarget::Smart, true, pw, sel);
        }
    }

    fn trigger_extract_here(&mut self, ctx: &egui::Context) {
        if let Some(ref l) = self.listing {
            let arch = l.archive_path.clone();
            let pw = self.archive_password.clone();
            let sel = self.selected_archive_paths();
            self.start_extract(ctx, arch, ExtractTarget::Here, true, pw, sel);
        }
    }

    fn trigger_extract_to_folder(&mut self, ctx: &egui::Context) {
        if let Some(ref l) = self.listing {
            let arch = l.archive_path.clone();
            let pw = self.archive_password.clone();
            let sel = self.selected_archive_paths();
            self.start_extract(ctx, arch, ExtractTarget::ToFolder, true, pw, sel);
        }
    }

    fn trigger_add_files_to_archive(&mut self, ctx: &egui::Context) {
        if !self.can_edit_archive() {
            return;
        }
        if let Some(files) = rfd::FileDialog::new()
            .set_title(self.i18n.t("addToArchive"))
            .pick_files()
        {
            if !files.is_empty() {
                let label = self.i18n.tf(
                    "itemCountLabel",
                    &[("count", files.len().to_string())],
                );
                self.start_edit(ctx, files, Vec::new(), Vec::new(), label);
            }
        }
    }

    // ─── 1. NATIVE MENU BAR ────────────────────────────────────────────────────
    fn render_menu_bar(&mut self, ctx: &egui::Context, p: ThemePalette) {
        egui::TopBottomPanel::top("rustrar_menu_bar")
            .exact_height(26.0)
            .frame(
                Frame::NONE
                    .fill(p.frame)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .inner_margin(Margin::symmetric(6, 2)),
            )
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    // File
                    ui.menu_button(self.i18n.t("menuFile"), |ui| {
                        ui.set_min_width(210.0);
                        if menu_item(ui, self.i18n.t("openArchive"), "Ctrl+O") {
                            ui.close_menu();
                            if let Some(path) = pick_archive_file(
                                self.i18n.t("openArchive"),
                                self.i18n.t("archivesFilterName"),
                            ) {
                                self.open_archive(path, None, true);
                            }
                        }
                        if menu_item(ui, self.i18n.t("createArchive"), "Ctrl+N") {
                            ui.close_menu();
                            let inputs = self.selected_disk_paths();
                            self.open_create_dialog(inputs);
                        }
                        ui.separator();
                        if menu_item(ui, self.i18n.t("refresh"), "F5") {
                            ui.close_menu();
                            self.refresh_view();
                        }
                        if menu_item(ui, self.i18n.t("settings"), "Ctrl+,") {
                            ui.close_menu();
                            self.settings_dlg.open = true;
                        }
                        ui.separator();
                        if menu_item(ui, self.i18n.t("exitApp"), "Alt+F4") {
                            ui.close_menu();
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });

                    // Commands
                    ui.menu_button(self.i18n.t("menuCommands"), |ui| {
                        ui.set_min_width(230.0);
                        let has_archive = self.listing.is_some();
                        let editable = self.can_edit_archive();

                        ui.add_enabled_ui(has_archive, |ui| {
                            if menu_item(ui, self.i18n.t("smartExtract"), "Alt+E") {
                                ui.close_menu();
                                self.trigger_smart_extract(ctx);
                            }
                            if menu_item(ui, self.i18n.t("extractToFolder"), "") {
                                ui.close_menu();
                                self.trigger_extract_to_folder(ctx);
                            }
                            if menu_item(ui, self.i18n.t("extractHere"), "") {
                                ui.close_menu();
                                self.trigger_extract_here(ctx);
                            }
                            if menu_item(ui, self.i18n.t("extractToEllipsis"), "") {
                                ui.close_menu();
                                self.open_extract_dialog();
                            }
                        });

                        ui.separator();

                        ui.add_enabled_ui(editable, |ui| {
                            if menu_item(ui, self.i18n.t("addToArchive"), "") {
                                ui.close_menu();
                                self.trigger_add_files_to_archive(ctx);
                            }
                            if ui
                                .add_enabled(
                                    !self.selected_paths.is_empty(),
                                    egui::Button::new(format!(
                                        "{}   (F2)",
                                        self.i18n.t("renameEntry")
                                    ))
                                    .frame(false),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                if let Some(entry) = self.first_selected_archive_entry() {
                                    self.rename_dlg.old_path = entry.path.clone();
                                    self.rename_dlg.new_path = entry.path;
                                    self.rename_dlg.open = true;
                                }
                            }
                            if ui
                                .add_enabled(
                                    !self.selected_paths.is_empty(),
                                    egui::Button::new(format!(
                                        "{}   (Del)",
                                        self.i18n.t("deleteEntry")
                                    ))
                                    .frame(false),
                                )
                                .clicked()
                            {
                                ui.close_menu();
                                self.delete_confirm_open = true;
                            }
                        });

                        ui.separator();

                        ui.add_enabled_ui(has_archive, |ui| {
                            if menu_item(ui, self.i18n.t("convert"), "") {
                                ui.close_menu();
                                self.open_convert_dialog();
                            }
                            if menu_item(ui, self.i18n.t("test"), "Alt+T") {
                                ui.close_menu();
                                self.start_test(ctx);
                            }
                            if self.is_split_archive()
                                && menu_item(ui, self.i18n.t("joinSplit"), "")
                            {
                                ui.close_menu();
                                self.join_current_split();
                            }
                        });
                    });

                    // Tools
                    ui.menu_button(self.i18n.t("menuTools"), |ui| {
                        ui.set_min_width(220.0);
                        if menu_item(ui, self.i18n.t("compareArchives"), "") {
                            ui.close_menu();
                            self.open_diff_dialog();
                        }
                        if menu_item(ui, self.i18n.t("quickBenchmark"), "") {
                            ui.close_menu();
                            self.open_benchmark_dialog();
                        }
                        ui.add_enabled_ui(self.listing.is_some(), |ui| {
                            if menu_item(ui, self.i18n.t("archiveComment"), "") {
                                ui.close_menu();
                                self.open_comment_dialog();
                            }
                        });
                    });

                    // View
                    ui.menu_button(self.i18n.t("menuView"), |ui| {
                        ui.set_min_width(220.0);
                        let sb_lbl = if self.sidebar_collapsed {
                            self.i18n.t("expandSidebar")
                        } else {
                            self.i18n.t("collapseSidebar")
                        };
                        if menu_item(ui, sb_lbl, "Ctrl+B") {
                            ui.close_menu();
                            self.sidebar_collapsed = !self.sidebar_collapsed;
                        }
                        ui.add_enabled_ui(self.listing.is_some(), |ui| {
                            if menu_item(ui, self.i18n.t("preview"), "Space") {
                                ui.close_menu();
                                self.preview_open = !self.preview_open;
                            }
                        });
                        ui.separator();
                        ui.menu_button(self.i18n.t("listDensity"), |ui| {
                            for (mode, key) in [
                                (DensityMode::Compact, "densityCompact"),
                                (DensityMode::Standard, "densityStandard"),
                                (DensityMode::Comfortable, "densityComfortable"),
                            ] {
                                if ui
                                    .selectable_label(self.prefs.density == mode, self.i18n.t(key))
                                    .clicked()
                                {
                                    self.prefs.density = mode;
                                    self.prefs.save();
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.menu_button(self.i18n.t("colorTheme"), |ui| {
                            for t in THEMES {
                                let active = self.prefs.theme == t.id;
                                let label = if t.is_featured {
                                    format!("● {} ★", t.name)
                                } else {
                                    format!("● {}", t.name)
                                };
                                let rt = RichText::new(label).color(if active {
                                    p.signal
                                } else {
                                    p.text
                                });
                                if ui.selectable_label(active, rt).clicked() {
                                    self.prefs.theme = t.id;
                                    self.prefs.save();
                                    ui.close_menu();
                                }
                            }
                        });
                    });

                    // Right side: optional update pill + version label
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("RustRAR v{}", env!("CARGO_PKG_VERSION")))
                                .size(11.0)
                                .color(p.text_subtle)
                                .monospace(),
                        );
                        if let Some(ref info) = self.update_info {
                            if info.update_available {
                                let lbl = self.i18n.tf(
                                    "updateBadge",
                                    &[("version", info.latest_version.clone())],
                                );
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(lbl)
                                                .size(10.5)
                                                .strong()
                                                .color(p.on_signal),
                                        )
                                        .fill(p.signal)
                                        .corner_radius(CornerRadius::same(3)),
                                    )
                                    .on_hover_text(self.i18n.tf(
                                        "updateAvailableTooltip",
                                        &[("version", info.latest_version.clone())],
                                    ))
                                    .clicked()
                                {
                                    self.settings_dlg.open = true;
                                }
                            }
                        }
                    });
                });
            });
    }

    // ─── 2. COMMAND RIBBON ─────────────────────────────────────────────────────
    fn render_command_ribbon(&mut self, ctx: &egui::Context, p: ThemePalette) {
        egui::TopBottomPanel::top("rustrar_ribbon")
            .exact_height(38.0)
            .frame(
                Frame::NONE
                    .fill(p.rail)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .inner_margin(Margin::symmetric(8, 5)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;

                    // Open archive
                    if ribbon_btn(ui, self.i18n.t("openArchive"), false, p).clicked() {
                        if let Some(path) = pick_archive_file(
                            self.i18n.t("openArchive"),
                            self.i18n.t("archivesFilterName"),
                        ) {
                            self.open_archive(path, None, true);
                        }
                    }

                    // Create archive (accent primary in disk mode)
                    let disk_sel_count = if self.listing.is_none() {
                        self.selected_paths.len()
                    } else {
                        0
                    };
                    let create_lbl = if disk_sel_count > 0 {
                        self.i18n
                            .tf("compressCount", &[("count", disk_sel_count.to_string())])
                    } else {
                        self.i18n.t("createArchive").to_owned()
                    };
                    if ribbon_btn(ui, &create_lbl, self.listing.is_none(), p).clicked() {
                        let inputs = self.selected_disk_paths();
                        self.open_create_dialog(inputs);
                    }

                    ui.separator();

                    if self.listing.is_some() {
                        // Primary extract button
                        let sel_count = self.selected_paths.len();
                        let smart_lbl = if sel_count > 0 {
                            self.i18n
                                .tf("extractSelectedCount", &[("count", sel_count.to_string())])
                        } else {
                            self.i18n.t("smartExtract").to_owned()
                        };
                        if ribbon_btn(ui, &smart_lbl, true, p).clicked() {
                            self.trigger_smart_extract(ctx);
                        }
                        if ribbon_btn(ui, self.i18n.t("extractHere"), false, p).clicked() {
                            self.trigger_extract_here(ctx);
                        }
                        if ribbon_btn(ui, self.i18n.t("extractToEllipsis"), false, p).clicked() {
                            self.open_extract_dialog();
                        }

                        ui.separator();

                        if self.can_edit_archive() {
                            if ribbon_btn(ui, self.i18n.t("addToArchive"), false, p).clicked() {
                                self.trigger_add_files_to_archive(ctx);
                            }
                            if !self.selected_paths.is_empty()
                                && ribbon_btn(ui, self.i18n.t("deleteEntry"), false, p).clicked()
                            {
                                self.delete_confirm_open = true;
                            }
                        }

                        if ribbon_btn(ui, self.i18n.t("convert"), false, p).clicked() {
                            self.open_convert_dialog();
                        }
                        if ribbon_btn(ui, self.i18n.t("test"), false, p).clicked() {
                            self.start_test(ctx);
                        }
                        if self.is_split_archive()
                            && ribbon_btn(ui, self.i18n.t("joinSplit"), false, p).clicked()
                        {
                            self.join_current_split();
                        }

                        ui.separator();

                        if ribbon_btn(ui, self.i18n.t("archiveComment"), false, p).clicked() {
                            self.open_comment_dialog();
                        }
                    } else {
                        // Disk mode quick tools
                        let single_selected_archive = if self.selected_paths.len() == 1 {
                            self.selected_paths
                                .iter()
                                .next()
                                .map(PathBuf::from)
                                .filter(|pb| is_archive_path(pb))
                        } else {
                            None
                        };
                        if let Some(arch) = single_selected_archive {
                            if ribbon_btn(ui, self.i18n.t("smartExtract"), true, p).clicked() {
                                self.start_extract(
                                    ctx,
                                    arch.clone(),
                                    ExtractTarget::Smart,
                                    true,
                                    None,
                                    Vec::new(),
                                );
                            }
                            if ribbon_btn(ui, self.i18n.t("extractHere"), false, p).clicked() {
                                self.start_extract(
                                    ctx,
                                    arch,
                                    ExtractTarget::Here,
                                    true,
                                    None,
                                    Vec::new(),
                                );
                            }
                            ui.separator();
                        }
                    }

                    if ribbon_btn(ui, self.i18n.t("compareShort"), false, p).clicked() {
                        self.open_diff_dialog();
                    }
                    if ribbon_btn(ui, self.i18n.t("quickBenchmark"), false, p).clicked() {
                        self.open_benchmark_dialog();
                    }

                    // Right-aligned utilities
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ribbon_btn(ui, self.i18n.t("settings"), false, p).clicked() {
                            self.settings_dlg.open = true;
                        }
                        if self.listing.is_some()
                            && ribbon_btn(ui, self.i18n.t("preview"), self.preview_open, p)
                                .on_hover_text(self.i18n.t("togglePreviewTooltip"))
                                .clicked()
                        {
                            self.preview_open = !self.preview_open;
                            if self.preview_open && self.preview_entry.is_none() {
                                if let Some(entry) = self.first_selected_archive_entry() {
                                    self.load_preview(ctx, entry);
                                }
                            }
                        }
                    });
                });
            });
    }

    // ─── 3. EXPLORER ADDRESS + FILTER BAR ──────────────────────────────────────
    fn render_address_bar(&mut self, ctx: &egui::Context, p: ThemePalette) {
        egui::TopBottomPanel::top("rustrar_address_bar")
            .exact_height(34.0)
            .frame(
                Frame::NONE
                    .fill(p.surface)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .inner_margin(Margin::symmetric(8, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;

                    if ui
                        .add_enabled(self.can_go_back(), egui::Button::new("←").min_size(Vec2::new(26.0, 24.0)))
                        .on_hover_text(self.i18n.t("navBackTooltip"))
                        .clicked()
                    {
                        self.go_back();
                    }
                    if ui
                        .add_enabled(
                            self.can_go_forward(),
                            egui::Button::new("→").min_size(Vec2::new(26.0, 24.0)),
                        )
                        .on_hover_text(self.i18n.t("navForwardTooltip"))
                        .clicked()
                    {
                        self.go_forward();
                    }
                    if ui
                        .add_enabled(self.can_go_up(), egui::Button::new("↑").min_size(Vec2::new(26.0, 24.0)))
                        .on_hover_text(self.i18n.t("navUpTooltip"))
                        .clicked()
                    {
                        self.go_up();
                    }
                    if ui
                        .add(egui::Button::new("⟳").min_size(Vec2::new(26.0, 24.0)))
                        .on_hover_text(self.i18n.t("refresh"))
                        .clicked()
                    {
                        self.refresh_view();
                    }

                    // Filter box width reserved on right
                    let filter_w = 210.0_f32;
                    let avail = (ui.available_width() - filter_w - 10.0).max(160.0);

                    // Breadcrumb / editable address bar
                    Frame::NONE
                        .fill(p.field_bg)
                        .stroke(Stroke::new(1.0_f32, p.line_strong))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::symmetric(8, 3))
                        .show(ui, |ui| {
                            ui.set_min_width(avail);
                            ui.set_max_width(avail);
                            ui.set_min_height(18.0);
                            self.render_breadcrumbs(ui, p);
                        });

                    // Filter input
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let search_empty = self.search_query.is_empty();
                        if !search_empty
                            && ui
                                .small_button("×")
                                .on_hover_text(self.i18n.t("clearFilter"))
                                .clicked()
                        {
                            self.search_query.clear();
                        }
                        let desired_w = if search_empty { filter_w } else { filter_w - 22.0 };
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.search_query)
                                .hint_text(format!("{} (Ctrl+F)", self.i18n.t("filterPlaceholder")))
                                .desired_width(desired_w),
                        );
                        if self.focus_search_next {
                            resp.request_focus();
                            self.focus_search_next = false;
                        }
                    });
                });
            });
    }

    fn render_breadcrumbs(&mut self, ui: &mut egui::Ui, p: ThemePalette) {
        if self.editing_address {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.address_draft)
                    .desired_width(ui.available_width())
                    .frame(false),
            );
            if self.focus_address_next {
                resp.request_focus();
                self.focus_address_next = false;
            }
            if ui.input(|i| i.key_pressed(Key::Enter)) {
                let target = PathBuf::from(self.address_draft.trim());
                self.editing_address = false;
                if target.is_dir() {
                    self.open_disk_folder(target, true);
                } else if target.is_file() && is_archive_path(&target) {
                    self.open_archive(target, None, true);
                } else {
                    self.banner_error = Some(format!("Path not found: {}", target.display()));
                }
            } else if ui.input(|i| i.key_pressed(Key::Escape)) || resp.lost_focus() {
                self.editing_address = false;
            }
            return;
        }

        if let Some(ref listing) = self.listing.clone() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                // Format pill
                Frame::NONE
                    .fill(p.selected)
                    .corner_radius(CornerRadius::same(3))
                    .inner_margin(Margin::symmetric(5, 1))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(listing.format.label())
                                .size(10.5)
                                .strong()
                                .color(p.signal)
                                .monospace(),
                        );
                    });

                // Archive root button
                let arch_name = path_basename(&listing.archive_path);
                if ui
                    .add(
                        egui::Button::new(RichText::new(&arch_name).strong().color(p.text))
                            .frame(false),
                    )
                    .clicked()
                {
                    if !self.archive_sub_path.is_empty() {
                        self.navigate_archive_sub_path(String::new());
                    }
                }

                // Subpath breadcrumbs
                let sub_parts: Vec<String> = self
                    .archive_sub_path
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect();
                for (idx, seg) in sub_parts.iter().enumerate() {
                    ui.label(RichText::new("›").color(p.text_subtle));
                    let target_sub = sub_parts[..=idx].join("/");
                    if ui
                        .add(egui::Button::new(RichText::new(seg).color(p.text_muted)).frame(false))
                        .clicked()
                    {
                        self.navigate_archive_sub_path(target_sub);
                    }
                }

                // Right-aligned ratio & encryption badges inside address bar
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if listing.has_encrypted_entries {
                        if ui
                            .small_button(RichText::new("AES").color(p.warn).size(10.5).strong())
                            .on_hover_text(self.i18n.t("password"))
                            .clicked()
                        {
                            self.pw_dlg.archive_path = listing.archive_path.clone();
                            self.pw_dlg.action = crate::state::PendingPasswordAction::Open;
                            self.pw_dlg.password.clear();
                            self.pw_dlg.error = None;
                            self.pw_dlg.open = true;
                        }
                    }
                    if listing.total_uncompressed > 0 && listing.archive_size > 0 {
                        let saved = 100.0
                            - (listing.archive_size as f64 / listing.total_uncompressed as f64)
                                * 100.0;
                        let lbl = if saved >= 0.0 {
                            format!("-{saved:.0}%")
                        } else {
                            format!("+{:.0}%", -saved)
                        };
                        ui.label(
                            RichText::new(lbl)
                                .monospace()
                                .size(11.0)
                                .color(if saved > 5.0 { p.synced } else { p.text_muted }),
                        );
                    }
                });
            });
        } else if let Some(ref disk_path) = self.disk_path.clone() {
            let mut nav_target: Option<PathBuf> = None;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let mut acc = PathBuf::new();
                let mut first = true;
                for comp in disk_path.components() {
                    acc.push(comp);
                    let raw = comp.as_os_str().to_string_lossy().into_owned();
                    let seg = raw.trim_end_matches('\\').to_owned();
                    if seg.is_empty() {
                        continue;
                    }
                    if !first {
                        ui.label(RichText::new("›").color(p.text_subtle));
                    }
                    first = false;
                    let target = acc.clone();
                    if ui
                        .add(egui::Button::new(RichText::new(seg).color(p.text)).frame(false))
                        .clicked()
                    {
                        nav_target = Some(target);
                    }
                }

                // Clicking remaining empty space switches to editable address path
                let rem = ui.available_size();
                if rem.x > 16.0 {
                    let (_, r) = ui.allocate_space(Vec2::new(rem.x, 18.0));
                    if ui
                        .interact(r, ui.id().with("addr_empty"), Sense::click())
                        .clicked()
                    {
                        self.address_draft = disk_path.to_string_lossy().into_owned();
                        self.editing_address = true;
                        self.focus_address_next = true;
                    }
                }
            });
            if let Some(target) = nav_target {
                self.open_disk_folder(target, true);
            }
        } else {
            ui.label(RichText::new(self.i18n.t("noArchiveOpen")).color(p.text_subtle));
        }
    }

    // ─── 4. LEFT SIDEBAR ───────────────────────────────────────────────────────
    fn render_sidebar(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context, p: ThemePalette) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            // Places
            sidebar_heading(ui, self.i18n.t("places"), p);
            let places = self.quick_places.clone();
            for place in places {
                let key = match place.id {
                    "home" => "placeHome",
                    "desktop" => "placeDesktop",
                    "downloads" => "placeDownloads",
                    "documents" => "placeDocuments",
                    _ => "placeHome",
                };
                let active = self.listing.is_none()
                    && self
                        .disk_path
                        .as_ref()
                        .is_some_and(|d| d == &place.path);
                if sidebar_row(ui, self.i18n.t(key), None, active, p).clicked() {
                    self.open_disk_folder(place.path, true);
                }
            }

            // Archive Scope (when archive open)
            if let Some(ref listing) = self.listing {
                ui.add_space(10.0);
                sidebar_heading(ui, self.i18n.t("archiveScope"), p);
                let total = listing.entries.len();
                let folders = listing.entries.iter().filter(|e| e.is_dir).count();
                let files = total.saturating_sub(folders);
                let encrypted = listing.entries.iter().filter(|e| e.encrypted).count();

                for (filter, key, count) in [
                    (EntryFilter::All, "filterAll", total),
                    (EntryFilter::Folders, "filterFolders", folders),
                    (EntryFilter::Files, "filterFiles", files),
                    (EntryFilter::Encrypted, "filterEncrypted", encrypted),
                ] {
                    if filter == EntryFilter::Encrypted && encrypted == 0 {
                        continue;
                    }
                    let active = self.entry_filter == filter;
                    if sidebar_row(ui, self.i18n.t(key), Some(&count.to_string()), active, p)
                        .clicked()
                    {
                        self.entry_filter = filter;
                        self.selected_paths.clear();
                    }
                }
            }

            // Tools
            ui.add_space(10.0);
            sidebar_heading(ui, self.i18n.t("toolsSection"), p);
            if sidebar_row(ui, self.i18n.t("compareArchives"), None, false, p).clicked() {
                self.open_diff_dialog();
            }
            if sidebar_row(ui, self.i18n.t("quickBenchmark"), None, false, p).clicked() {
                self.open_benchmark_dialog();
            }
            if self.listing.is_some()
                && sidebar_row(ui, self.i18n.t("archiveComment"), None, false, p).clicked()
            {
                self.open_comment_dialog();
            }

            // Recent Archives (with Clear All + inline × + right-click menu)
            if !self.prefs.recent_archives.is_empty() {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(self.i18n.t("recentArchives").to_uppercase())
                            .size(10.5)
                            .strong()
                            .color(p.text_subtle),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(self.i18n.t("clearAll"))
                                        .size(10.5)
                                        .color(p.text_muted),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            self.prefs.clear_recents();
                        }
                    });
                });
                ui.add_space(2.0);

                let recents = self.prefs.recent_archives.clone();
                let mut open_recent: Option<PathBuf> = None;
                let mut remove_recent: Option<String> = None;
                let mut clear_all = false;

                for path_str in recents {
                    let pb = PathBuf::from(&path_str);
                    let name = path_basename(&pb);
                    let active = self
                        .listing
                        .as_ref()
                        .is_some_and(|l| l.archive_path == pb);

                    let row_resp = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let avail_w = (ui.available_width() - 22.0).max(60.0);
                            let btn = egui::Button::new(
                                RichText::new(&name)
                                    .size(12.0)
                                    .color(if active { p.signal } else { p.text }),
                            )
                            .fill(if active { p.selected } else { Color32::TRANSPARENT })
                            .frame(active)
                            .truncate()
                            .min_size(Vec2::new(avail_w, 22.0));
                            let resp = ui.add(btn).on_hover_text(&path_str);
                            if resp.clicked() {
                                open_recent = Some(pb.clone());
                            }
                            resp.context_menu(|ui| {
                                if ui.button(self.i18n.t("openArchive")).clicked() {
                                    open_recent = Some(pb.clone());
                                    ui.close_menu();
                                }
                                if ui.button(self.i18n.t("openFolder")).clicked() {
                                    win32::open_folder_in_explorer(&pb);
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button(self.i18n.t("removeFromRecent")).clicked() {
                                    remove_recent = Some(path_str.clone());
                                    ui.close_menu();
                                }
                                if ui.button(self.i18n.t("clearAll")).clicked() {
                                    clear_all = true;
                                    ui.close_menu();
                                }
                            });

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("×").size(12.0).color(p.text_subtle),
                                    )
                                    .frame(false)
                                    .min_size(Vec2::new(18.0, 20.0)),
                                )
                                .on_hover_text(self.i18n.t("removeFromRecent"))
                                .clicked()
                            {
                                remove_recent = Some(path_str.clone());
                            }
                        })
                        .response;
                    let _ = row_resp;
                }

                if clear_all {
                    self.prefs.clear_recents();
                } else if let Some(rem) = remove_recent {
                    self.prefs.remove_recent(&rem);
                }
                if let Some(pb) = open_recent {
                    self.open_archive(pb, None, true);
                }
            }
        });
    }

    // ─── 5. CENTRAL EXPLORER TABLE ─────────────────────────────────────────────
    fn render_central_explorer(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: ThemePalette) {
        // Error banner
        if let Some(err) = self.banner_error.clone() {
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.danger))
                .inner_margin(Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&err).color(p.danger).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.small_button("×").clicked() {
                                self.banner_error = None;
                            }
                        });
                    });
                });
        }

        if self.listing.is_some() {
            self.render_archive_table(ui, ctx, p);
        } else if self.disk_path.is_some() {
            self.render_disk_table(ui, ctx, p);
        } else {
            self.render_empty_welcome(ui, p);
        }
    }

    fn render_empty_welcome(&mut self, ui: &mut egui::Ui, p: ThemePalette) {
        ui.centered_and_justified(|ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(100.0);
                ui.label(
                    RichText::new(self.i18n.t("emptyTitle"))
                        .size(18.0)
                        .strong()
                        .color(p.text),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(self.i18n.t("emptyDescription"))
                        .size(12.5)
                        .color(p.text_muted),
                );
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ribbon_btn(ui, self.i18n.t("openArchive"), true, p).clicked() {
                        if let Some(path) = pick_archive_file(
                            self.i18n.t("openArchive"),
                            self.i18n.t("archivesFilterName"),
                        ) {
                            self.open_archive(path, None, true);
                        }
                    }
                    if ribbon_btn(ui, self.i18n.t("createArchive"), false, p).clicked() {
                        self.open_create_dialog(Vec::new());
                    }
                });
            });
        });
    }

    fn render_archive_table(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: ThemePalette) {
        let rows: Vec<DisplayArchiveRow> = self.visible_archive_rows();
        let show_parent = self.can_go_up() && self.search_query.trim().is_empty() && self.entry_filter == EntryFilter::All;
        let row_h = self.prefs.density.row_height();
        let editable = self.can_edit_archive();
        let total_rows = rows.len() + usize::from(show_parent);
        let up_icon = self.icons.dir(ctx);
        let icons: Vec<Option<egui::TextureHandle>> = rows
            .iter()
            .map(|r| {
                if r.entry.is_dir {
                    self.icons.dir(ctx)
                } else {
                    self.icons.by_name(ctx, &r.entry.name)
                }
            })
            .collect();

        let mut nav_sub: Option<String> = None;
        let mut go_up_now = false;
        let mut preview_target: Option<ArchiveEntry> = None;
        let mut click_select: Option<(String, bool, bool)> = None;
        let mut right_click_select: Option<String> = None;
        let mut ctx_action: Option<ArchiveRowAction> = None;

        let table_rect = ui.available_rect_before_wrap();

        let scroll_out = egui::ScrollArea::horizontal().show(ui, |ui| {
            let table = TableBuilder::new(ui)
                .id_salt("archive_table")
                .striped(false)
                .resizable(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .sense(Sense::click())
                .column(Column::remainder().at_least(220.0).clip(true))
                .column(Column::initial(92.0).at_least(68.0).clip(true))
                .column(Column::initial(96.0).at_least(68.0).clip(true))
                .column(Column::initial(88.0).at_least(64.0).clip(true))
                .column(Column::initial(132.0).at_least(96.0).clip(true))
                .column(Column::initial(96.0).at_least(64.0).clip(true));

            table
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colName"), SortField::Name, p);
                    });
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colSize"), SortField::Size, p);
                    });
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colPacked"), SortField::Packed, p);
                    });
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colRatio"), SortField::Ratio, p);
                    });
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colModified"), SortField::Modified, p);
                    });
                    header.col(|ui| {
                        ui.label(
                            RichText::new(self.i18n.t("colMethod"))
                                .size(11.5)
                                .strong()
                                .color(p.text_muted),
                        );
                    });
                })
                .body(|body| {
                    body.rows(row_h, total_rows, |mut row| {
                        let idx = row.index();
                        if show_parent && idx == 0 {
                            row.col(|ui| {
                                draw_icon(ui, &up_icon, true, p);
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("..  ({})", self.i18n.t("parentFolder")))
                                        .color(p.text_muted)
                                        .strong(),
                                );
                            });
                            for _ in 0..5 {
                                row.col(|_| {});
                            }
                            if row.response().double_clicked() {
                                go_up_now = true;
                            }
                            return;
                        }

                        let data_idx = idx - usize::from(show_parent);
                        let item = &rows[data_idx];
                        let e = &item.entry;
                        let selected = self.selected_paths.contains(&e.path);
                        row.set_selected(selected);

                        // Col 1: Name
                        row.col(|ui| {
                            draw_icon(ui, &icons[data_idx], e.is_dir, p);
                            ui.add_space(4.0);
                            let name_txt = if e.is_dir {
                                RichText::new(&e.name).strong().color(p.text)
                            } else {
                                RichText::new(&e.name).color(p.text)
                            };
                            ui.label(name_txt);
                            if e.encrypted {
                                ui.label(RichText::new("AES").monospace().size(10.0).color(p.warn));
                            }
                        });

                        // Col 2: Size
                        row.col(|ui| {
                            let s = if e.is_dir {
                                "—".to_owned()
                            } else {
                                format_bytes(e.size)
                            };
                            ui.label(RichText::new(s).monospace().size(11.5).color(p.text_muted));
                        });

                        // Col 3: Packed
                        row.col(|ui| {
                            let s = if e.is_dir {
                                "—".to_owned()
                            } else {
                                e.compressed_size
                                    .map(format_bytes)
                                    .unwrap_or_else(|| "—".to_owned())
                            };
                            ui.label(RichText::new(s).monospace().size(11.5).color(p.text_muted));
                        });

                        // Col 4: Ratio + micro bar
                        row.col(|ui| {
                            if !e.is_dir {
                                if let Some(ratio) = e.ratio {
                                    let clamped = ratio.clamp(0.0, 100.0) as f32;
                                    let (bar_rect, _) =
                                        ui.allocate_exact_size(Vec2::new(26.0, 5.0), Sense::hover());
                                    ui.painter().rect_filled(bar_rect, 2.0, p.line);
                                    let fill_w = bar_rect.width() * (clamped / 100.0);
                                    let fill_rect = Rect::from_min_size(
                                        bar_rect.min,
                                        Vec2::new(fill_w, bar_rect.height()),
                                    );
                                    ui.painter().rect_filled(fill_rect, 2.0, p.signal);
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!("{ratio:.0}%"))
                                            .monospace()
                                            .size(11.0)
                                            .color(p.text_muted),
                                    );
                                } else {
                                    ui.label(RichText::new("—").color(p.text_subtle));
                                }
                            }
                        });

                        // Col 5: Modified
                        row.col(|ui| {
                            ui.label(
                                RichText::new(e.modified.as_deref().unwrap_or("—"))
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_subtle),
                            );
                        });

                        // Col 6: Method
                        row.col(|ui| {
                            let lbl = if e.is_dir {
                                self.i18n.t("typeFolder")
                            } else {
                                e.method.as_deref().unwrap_or("—")
                            };
                            ui.label(RichText::new(lbl).size(11.5).color(p.text_subtle));
                        });

                        let resp = row.response();
                        if resp.clicked() {
                            let mods = ctx.input(|i| i.modifiers);
                            click_select = Some((e.path.clone(), mods.ctrl || mods.command, mods.shift));
                            if self.preview_open && !e.is_dir {
                                preview_target = Some(e.clone());
                            }
                        }
                        if resp.double_clicked() {
                            if e.is_dir {
                                nav_sub = Some(e.path.clone());
                            } else {
                                preview_target = Some(e.clone());
                            }
                        }
                        if resp.secondary_clicked() && !selected {
                            right_click_select = Some(e.path.clone());
                        }
                        resp.context_menu(|ui| {
                            if e.is_dir {
                                if ui.button(self.i18n.t("openFolder")).clicked() {
                                    ctx_action = Some(ArchiveRowAction::OpenDir(e.path.clone()));
                                    ui.close_menu();
                                }
                            } else if ui.button(self.i18n.t("preview")).clicked() {
                                ctx_action = Some(ArchiveRowAction::Preview(e.clone()));
                                ui.close_menu();
                            }
                            ui.separator();
                            if ui.button(self.i18n.t("smartExtract")).clicked() {
                                ctx_action = Some(ArchiveRowAction::ExtractSmart);
                                ui.close_menu();
                            }
                            if ui.button(self.i18n.t("extractHere")).clicked() {
                                ctx_action = Some(ArchiveRowAction::ExtractHere);
                                ui.close_menu();
                            }
                            if ui.button(self.i18n.t("extractToEllipsis")).clicked() {
                                ctx_action = Some(ArchiveRowAction::ExtractDialog);
                                ui.close_menu();
                            }
                            ui.separator();
                            if editable {
                                if ui.button(self.i18n.t("addToArchive")).clicked() {
                                    ctx_action = Some(ArchiveRowAction::AddFiles);
                                    ui.close_menu();
                                }
                                if ui.button(self.i18n.t("renameEntry")).clicked() {
                                    ctx_action = Some(ArchiveRowAction::Rename(e.path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button(self.i18n.t("deleteEntry")).clicked() {
                                    ctx_action = Some(ArchiveRowAction::Delete);
                                    ui.close_menu();
                                }
                                ui.separator();
                            }
                            if ui.button(self.i18n.t("copyArchivePath")).clicked() {
                                ctx_action = Some(ArchiveRowAction::CopyPath(e.path.clone()));
                                ui.close_menu();
                            }
                        });
                    });
                });
        });

        let empty_top = scroll_out.inner_rect.max.y.max(table_rect.min.y);
        let empty_rect = Rect::from_min_max(
            Pos2::new(table_rect.min.x, empty_top),
            table_rect.max,
        );
        if empty_rect.height() > 2.0 && empty_rect.width() > 2.0 {
            let empty_resp = ui.interact(
                empty_rect,
                ui.id().with("archive_empty_space_ctx"),
                Sense::click(),
            );
            empty_resp.context_menu(|ui| {
                if ui.button(self.i18n.t("smartExtract")).clicked() {
                    ctx_action = Some(ArchiveRowAction::ExtractSmart);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("extractHere")).clicked() {
                    ctx_action = Some(ArchiveRowAction::ExtractHere);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("extractToEllipsis")).clicked() {
                    ctx_action = Some(ArchiveRowAction::ExtractDialog);
                    ui.close_menu();
                }
                ui.separator();
                if editable && ui.button(self.i18n.t("addToArchive")).clicked() {
                    ctx_action = Some(ArchiveRowAction::AddFiles);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("convert")).clicked() {
                    ctx_action = Some(ArchiveRowAction::Convert);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("test")).clicked() {
                    ctx_action = Some(ArchiveRowAction::Test);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(self.i18n.t("selectAll")).clicked() {
                    ctx_action = Some(ArchiveRowAction::SelectAll);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("refresh")).clicked() {
                    ctx_action = Some(ArchiveRowAction::Refresh);
                    ui.close_menu();
                }
            });
        }

        // Apply deferred state mutations cleanly
        if let Some(p_sel) = right_click_select {
            self.selected_paths.clear();
            self.selected_paths.insert(p_sel.clone());
            self.focused_path = Some(p_sel.clone());
            self.last_anchor = Some(p_sel);
        }
        if let Some((path, ctrl, shift)) = click_select {
            let ordered: Vec<String> = rows.iter().map(|r| r.entry.path.clone()).collect();
            self.apply_row_selection(&ordered, &path, ctrl, shift);
        }
        if go_up_now {
            self.go_up();
        }
        if let Some(sub) = nav_sub {
            self.navigate_archive_sub_path(sub);
        }
        if let Some(entry) = preview_target {
            self.load_preview(ctx, entry);
        }
        if let Some(act) = ctx_action {
            match act {
                ArchiveRowAction::OpenDir(s) => self.navigate_archive_sub_path(s),
                ArchiveRowAction::Preview(e) => self.load_preview(ctx, e),
                ArchiveRowAction::ExtractSmart => self.trigger_smart_extract(ctx),
                ArchiveRowAction::ExtractHere => self.trigger_extract_here(ctx),
                ArchiveRowAction::ExtractDialog => self.open_extract_dialog(),
                ArchiveRowAction::AddFiles => self.trigger_add_files_to_archive(ctx),
                ArchiveRowAction::Rename(path) => {
                    self.rename_dlg.old_path = path.clone();
                    self.rename_dlg.new_path = path;
                    self.rename_dlg.open = true;
                }
                ArchiveRowAction::Delete => {
                    if !self.selected_paths.is_empty() {
                        self.delete_confirm_open = true;
                    }
                }
                ArchiveRowAction::CopyPath(s) => {
                    ctx.copy_text(s);
                }
                ArchiveRowAction::Convert => self.open_convert_dialog(),
                ArchiveRowAction::Test => self.start_test(ctx),
                ArchiveRowAction::SelectAll => self.select_all(),
                ArchiveRowAction::Refresh => self.refresh_view(),
            }
        }
    }

    fn render_disk_table(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: ThemePalette) {
        let items: Vec<DiskItem> = self.visible_disk_items();
        let show_parent = self.can_go_up() && self.search_query.trim().is_empty();
        let row_h = self.prefs.density.row_height();
        let total_rows = items.len() + usize::from(show_parent);
        let up_icon = self.icons.dir(ctx);
        let icons: Vec<Option<egui::TextureHandle>> = items
            .iter()
            .map(|d| {
                if d.is_dir {
                    self.icons.dir(ctx)
                } else if crate::icons::has_own_icon(&d.name) {
                    self.icons.real(ctx, &d.path)
                } else {
                    self.icons.by_name(ctx, &d.name)
                }
            })
            .collect();

        let mut go_up_now = false;
        let mut open_dir: Option<PathBuf> = None;
        let mut open_arch: Option<PathBuf> = None;
        let mut click_select: Option<(String, bool, bool)> = None;
        let mut right_click_select: Option<String> = None;
        let mut disk_action: Option<DiskRowAction> = None;

        let table_rect = ui.available_rect_before_wrap();

        let scroll_out = egui::ScrollArea::horizontal().show(ui, |ui| {
            let table = TableBuilder::new(ui)
                .id_salt("disk_table")
                .striped(false)
                .resizable(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .sense(Sense::click())
                .column(Column::remainder().at_least(260.0).clip(true))
                .column(Column::initial(96.0).at_least(70.0).clip(true))
                .column(Column::initial(110.0).at_least(76.0).clip(true))
                .column(Column::initial(140.0).at_least(100.0).clip(true));

            table
                .header(26.0, |mut header| {
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colName"), SortField::Name, p);
                    });
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colSize"), SortField::Size, p);
                    });
                    header.col(|ui| {
                        ui.label(
                            RichText::new(self.i18n.t("colType"))
                                .size(11.5)
                                .strong()
                                .color(p.text_muted),
                        );
                    });
                    header.col(|ui| {
                        self.sort_header(ui, self.i18n.t("colModified"), SortField::Modified, p);
                    });
                })
                .body(|body| {
                    body.rows(row_h, total_rows, |mut row| {
                        let idx = row.index();
                        if show_parent && idx == 0 {
                            row.col(|ui| {
                                draw_icon(ui, &up_icon, true, p);
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!("..  ({})", self.i18n.t("parentFolder")))
                                        .color(p.text_muted)
                                        .strong(),
                                );
                            });
                            for _ in 0..3 {
                                row.col(|_| {});
                            }
                            if row.response().double_clicked() {
                                go_up_now = true;
                            }
                            return;
                        }

                        let disk_idx = idx - usize::from(show_parent);
                        let item = &items[disk_idx];
                        let selected = self.selected_paths.contains(&item.path_str);
                        row.set_selected(selected);

                        // Name
                        row.col(|ui| {
                            draw_icon(ui, &icons[disk_idx], item.is_dir, p);
                            ui.add_space(4.0);
                            let rt = if item.is_dir || item.is_archive {
                                RichText::new(&item.name).strong().color(p.text)
                            } else {
                                RichText::new(&item.name).color(p.text)
                            };
                            ui.label(rt);
                        });

                        // Size
                        row.col(|ui| {
                            let s = if item.is_dir {
                                "—".to_owned()
                            } else {
                                format_bytes(item.size)
                            };
                            ui.label(RichText::new(s).monospace().size(11.5).color(p.text_muted));
                        });

                        // Type
                        row.col(|ui| {
                            let ty = if item.is_dir {
                                self.i18n.t("typeFolder")
                            } else if item.is_archive {
                                self.i18n.t("typeArchive")
                            } else {
                                self.i18n.t("typeFile")
                            };
                            ui.label(
                                RichText::new(ty)
                                    .size(11.5)
                                    .color(if item.is_archive { p.signal } else { p.text_subtle }),
                            );
                        });

                        // Modified
                        row.col(|ui| {
                            ui.label(
                                RichText::new(item.modified.as_deref().unwrap_or("—"))
                                    .monospace()
                                    .size(11.0)
                                    .color(p.text_subtle),
                            );
                        });

                        let resp = row.response();
                        if resp.clicked() {
                            let mods = ctx.input(|i| i.modifiers);
                            click_select = Some((
                                item.path_str.clone(),
                                mods.ctrl || mods.command,
                                mods.shift,
                            ));
                        }
                        if resp.double_clicked() {
                            if item.is_dir {
                                open_dir = Some(item.path.clone());
                            } else if item.is_archive {
                                open_arch = Some(item.path.clone());
                            }
                        }
                        if resp.secondary_clicked() && !selected {
                            right_click_select = Some(item.path_str.clone());
                        }
                        resp.context_menu(|ui| {
                            if item.is_dir {
                                if ui.button(self.i18n.t("openFolder")).clicked() {
                                    disk_action = Some(DiskRowAction::OpenDir(item.path.clone()));
                                    ui.close_menu();
                                }
                            } else if item.is_archive {
                                if ui.button(self.i18n.t("openArchive")).clicked() {
                                    disk_action =
                                        Some(DiskRowAction::OpenArchive(item.path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button(self.i18n.t("smartExtract")).clicked() {
                                    disk_action =
                                        Some(DiskRowAction::ExtractSmart(item.path.clone()));
                                    ui.close_menu();
                                }
                                if ui.button(self.i18n.t("extractHere")).clicked() {
                                    disk_action =
                                        Some(DiskRowAction::ExtractHere(item.path.clone()));
                                    ui.close_menu();
                                }
                                ui.separator();
                            }
                            if ui.button(self.i18n.t("compressWithRustyRar")).clicked() {
                                disk_action = Some(DiskRowAction::CompressSelected);
                                ui.close_menu();
                            }
                            if ui.button(self.i18n.t("copyPath")).clicked() {
                                disk_action = Some(DiskRowAction::CopyPath(item.path_str.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Explorer").clicked() {
                                disk_action = Some(DiskRowAction::RevealExplorer(item.path.clone()));
                                ui.close_menu();
                            }
                        });
                    });
                });
        });

        let empty_top = scroll_out.inner_rect.max.y.max(table_rect.min.y);
        let empty_rect = Rect::from_min_max(
            Pos2::new(table_rect.min.x, empty_top),
            table_rect.max,
        );
        if empty_rect.height() > 2.0 && empty_rect.width() > 2.0 {
            let empty_resp = ui.interact(
                empty_rect,
                ui.id().with("disk_empty_space_ctx"),
                Sense::click(),
            );
            empty_resp.context_menu(|ui| {
                if ui.button(self.i18n.t("openArchive")).clicked() {
                    disk_action = Some(DiskRowAction::PickArchive);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("createArchive")).clicked() {
                    disk_action = Some(DiskRowAction::CompressSelected);
                    ui.close_menu();
                }
                ui.separator();
                if ui.button(self.i18n.t("selectAll")).clicked() {
                    disk_action = Some(DiskRowAction::SelectAll);
                    ui.close_menu();
                }
                if ui.button(self.i18n.t("refresh")).clicked() {
                    disk_action = Some(DiskRowAction::Refresh);
                    ui.close_menu();
                }
                if let Some(ref cur) = self.disk_path.clone() {
                    if ui.button(self.i18n.t("openFolder")).clicked() {
                        disk_action = Some(DiskRowAction::RevealExplorer(cur.clone()));
                        ui.close_menu();
                    }
                }
            });
        }

        if let Some(p_sel) = right_click_select {
            self.selected_paths.clear();
            self.selected_paths.insert(p_sel.clone());
            self.focused_path = Some(p_sel.clone());
            self.last_anchor = Some(p_sel);
        }
        if let Some((path, ctrl, shift)) = click_select {
            let ordered: Vec<String> = items.iter().map(|d| d.path_str.clone()).collect();
            self.apply_row_selection(&ordered, &path, ctrl, shift);
        }
        if go_up_now {
            self.go_up();
        }
        if let Some(d) = open_dir {
            self.open_disk_folder(d, true);
        }
        if let Some(a) = open_arch {
            self.open_archive(a, None, true);
        }
        if let Some(act) = disk_action {
            match act {
                DiskRowAction::OpenDir(d) => self.open_disk_folder(d, true),
                DiskRowAction::OpenArchive(a) => self.open_archive(a, None, true),
                DiskRowAction::ExtractSmart(a) => {
                    self.start_extract(ctx, a, ExtractTarget::Smart, true, None, Vec::new());
                }
                DiskRowAction::ExtractHere(a) => {
                    self.start_extract(ctx, a, ExtractTarget::Here, true, None, Vec::new());
                }
                DiskRowAction::CompressSelected => {
                    let inputs = self.selected_disk_paths();
                    self.open_create_dialog(inputs);
                }
                DiskRowAction::CopyPath(s) => ctx.copy_text(s),
                DiskRowAction::RevealExplorer(p) => win32::open_folder_in_explorer(&p),
                DiskRowAction::PickArchive => {
                    if let Some(path) = pick_archive_file(
                        self.i18n.t("openArchive"),
                        self.i18n.t("archivesFilterName"),
                    ) {
                        self.open_archive(path, None, true);
                    }
                }
                DiskRowAction::SelectAll => self.select_all(),
                DiskRowAction::Refresh => self.refresh_view(),
            }
        }
    }

    fn apply_row_selection(&mut self, ordered: &[String], path: &str, ctrl: bool, shift: bool) {
        if shift {
            if let Some(ref anchor) = self.last_anchor {
                if let (Some(a), Some(b)) = (
                    ordered.iter().position(|x| x == anchor),
                    ordered.iter().position(|x| x == path),
                ) {
                    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                    self.selected_paths.clear();
                    for item in &ordered[lo..=hi] {
                        self.selected_paths.insert(item.clone());
                    }
                    self.focused_path = Some(path.to_owned());
                    return;
                }
            }
        }
        if ctrl {
            if !self.selected_paths.remove(path) {
                self.selected_paths.insert(path.to_owned());
            }
            self.focused_path = Some(path.to_owned());
            self.last_anchor = Some(path.to_owned());
        } else {
            self.selected_paths.clear();
            self.selected_paths.insert(path.to_owned());
            self.focused_path = Some(path.to_owned());
            self.last_anchor = Some(path.to_owned());
        }
    }

    fn sort_header(&mut self, ui: &mut egui::Ui, label: &str, field: SortField, p: ThemePalette) {
        let active = self.sort_field == field;
        let text = if active {
            let arrow = if self.sort_dir == SortDir::Asc {
                " ▲"
            } else {
                " ▼"
            };
            format!("{label}{arrow}")
        } else {
            label.to_owned()
        };
        let rt = RichText::new(text).size(11.5).strong().color(if active {
            p.signal
        } else {
            p.text_muted
        });
        if ui.add(egui::Button::new(rt).frame(false)).clicked() {
            if self.sort_field == field {
                self.sort_dir = match self.sort_dir {
                    SortDir::Asc => SortDir::Desc,
                    SortDir::Desc => SortDir::Asc,
                };
            } else {
                self.sort_field = field;
                self.sort_dir = SortDir::Asc;
            }
        }
    }

    // ─── 6. RIGHT PREVIEW & HASH INSPECTOR PANE ────────────────────────────────
    fn render_preview_pane(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, p: ThemePalette) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(self.i18n.t("preview").to_uppercase())
                    .size(10.5)
                    .strong()
                    .color(p.text_subtle),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(self.i18n.t("closePreview"))
                    .clicked()
                {
                    self.preview_open = false;
                }
            });
        });
        ui.separator();

        let Some(entry) = self.preview_entry.clone() else {
            ui.add_space(18.0);
            ui.label(RichText::new(self.i18n.t("noFileSelected")).strong());
            ui.label(
                RichText::new(self.i18n.t("noFileSelectedDesc"))
                    .size(12.0)
                    .color(p.text_muted),
            );
            return;
        };

        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.label(RichText::new(&entry.name).strong().size(13.5));
            ui.label(
                RichText::new(&entry.path)
                    .monospace()
                    .size(10.5)
                    .color(p.text_subtle),
            );
            ui.add_space(6.0);

            // Metadata grid
            Frame::NONE
                .fill(p.surface)
                .stroke(Stroke::new(1.0_f32, p.line))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    egui::Grid::new("preview_meta_grid")
                        .num_columns(2)
                        .spacing([12.0, 4.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new(self.i18n.t("colSize")).color(p.text_muted).size(11.5));
                            ui.label(RichText::new(format_bytes(entry.size)).monospace().size(11.5));
                            ui.end_row();

                            if let Some(packed) = entry.compressed_size {
                                ui.label(RichText::new(self.i18n.t("colPacked")).color(p.text_muted).size(11.5));
                                ui.label(RichText::new(format_bytes(packed)).monospace().size(11.5));
                                ui.end_row();
                            }
                            if let Some(ref m) = entry.method {
                                ui.label(RichText::new(self.i18n.t("colMethod")).color(p.text_muted).size(11.5));
                                ui.label(RichText::new(m).monospace().size(11.5));
                                ui.end_row();
                            }
                            if let Some(crc) = entry.crc32 {
                                ui.label(RichText::new("CRC32").color(p.text_muted).size(11.5));
                                ui.label(RichText::new(format!("{crc:08X}")).monospace().size(11.5));
                                ui.end_row();
                            }
                        });
                });

            ui.add_space(6.0);

            // Quick extract & copy path
            ui.horizontal(|ui| {
                let btn_lbl = if entry.is_dir {
                    self.i18n.t("extractFolder")
                } else {
                    self.i18n.t("extract")
                };
                if ribbon_btn(ui, btn_lbl, true, p).clicked() {
                    if let Some(ref l) = self.listing {
                        let arch = l.archive_path.clone();
                        let pw = self.archive_password.clone();
                        self.start_extract(
                            ctx,
                            arch,
                            ExtractTarget::Smart,
                            true,
                            pw,
                            vec![entry.path.clone()],
                        );
                    }
                }
                if ribbon_btn(ui, self.i18n.t("copyArchivePath"), false, p).clicked() {
                    ctx.copy_text(entry.path.clone());
                    self.copied_notice = Some(("PATH".to_owned(), ctx.input(|i| i.time) + 1.5));
                }
            });

            if entry.is_dir {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(self.i18n.t("folderInsideArchiveDesc"))
                        .size(12.0)
                        .color(p.text_muted),
                );
                return;
            }

            // Checksums (SHA-256 / MD5 / BLAKE3)
            ui.add_space(8.0);
            ui.label(
                RichText::new(self.i18n.t("hashesTitle").to_uppercase())
                    .size(10.5)
                    .strong()
                    .color(p.text_subtle),
            );
            ui.add_space(4.0);
            if self.hashes_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(self.i18n.t("computingHashes"));
                });
            } else if let Some(ref h) = self.entry_hashes.clone() {
                Frame::NONE
                    .fill(p.field_bg)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(6))
                    .show(ui, |ui| {
                        for (algo, val) in [
                            ("SHA-256", h.sha256.as_str()),
                            ("MD5", h.md5.as_str()),
                            ("BLAKE3", h.blake3.as_str()),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(algo)
                                        .size(10.5)
                                        .strong()
                                        .color(p.signal)
                                        .monospace(),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let copied = self
                                        .copied_notice
                                        .as_ref()
                                        .is_some_and(|(k, _)| k == algo);
                                    let lbl = if copied {
                                        self.i18n.t("copied")
                                    } else {
                                        "Copy"
                                    };
                                    if ui.small_button(lbl).clicked() {
                                        ctx.copy_text(val.to_owned());
                                        self.copied_notice = Some((
                                            algo.to_owned(),
                                            ctx.input(|i| i.time) + 1.6,
                                        ));
                                    }
                                });
                            });
                            ui.label(
                                RichText::new(val)
                                    .monospace()
                                    .size(10.5)
                                    .color(p.text_muted),
                            );
                            ui.add_space(3.0);
                        }
                    });
            } else {
                if ui.button(self.i18n.t("computeHashes")).clicked() {
                    self.compute_hashes(ctx, &entry);
                }
                if let Some(ref e) = self.hashes_error {
                    ui.label(RichText::new(e).color(p.danger).size(11.5));
                }
            }

            ui.add_space(8.0);
            ui.separator();
            ui.add_space(4.0);

            // Content Preview
            if self.preview_loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(self.i18n.t("startingEllipsis"));
                });
            } else if let Some(ref err) = self.preview_error {
                ui.label(RichText::new(err).color(p.danger).size(12.0));
            } else if let Some(ref content) = self.preview_content {
                match content {
                    PreviewContent::Text {
                        text,
                        truncated,
                        language,
                        ..
                    } => {
                        ui.horizontal(|ui| {
                            if !language.is_empty() {
                                ui.label(
                                    RichText::new(language.to_uppercase())
                                        .monospace()
                                        .size(10.5)
                                        .color(p.signal),
                                );
                            }
                            if *truncated {
                                ui.label(
                                    RichText::new(self.i18n.t("truncatedAt512Kb"))
                                        .size(10.5)
                                        .color(p.warn),
                                );
                            }
                        });
                        ui.add_space(4.0);
                        Frame::NONE
                            .fill(p.field_bg)
                            .stroke(Stroke::new(1.0_f32, p.line))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::same(6))
                            .show(ui, |ui| {
                                let mut view_str = text.as_str();
                                egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::multiline(&mut view_str)
                                            .font(egui::TextStyle::Monospace)
                                            .desired_width(f32::INFINITY)
                                            .frame(false),
                                    );
                                });
                            });
                    }
                    PreviewContent::Image { mime, .. } => {
                        ui.label(
                            RichText::new(mime)
                                .monospace()
                                .size(10.5)
                                .color(p.text_subtle),
                        );
                        ui.add_space(4.0);
                        if let Some(ref tex) = self.preview_texture {
                            let max_w = ui.available_width().max(120.0);
                            ui.add(
                                egui::Image::new(tex)
                                    .max_width(max_w)
                                    .max_height(360.0)
                                    .corner_radius(CornerRadius::same(4)),
                            );
                        }
                    }
                    PreviewContent::Pdf { .. } => {
                        ui.label(RichText::new(self.i18n.t("pdfDocument")).strong());
                        ui.label(
                            RichText::new(format_bytes(entry.size))
                                .monospace()
                                .color(p.text_muted),
                        );
                    }
                    PreviewContent::Binary {
                        size,
                        hex_head,
                        message,
                    } => {
                        ui.label(
                            RichText::new(format!("{message} · {}", format_bytes(*size)))
                                .size(11.5)
                                .color(p.text_muted),
                        );
                        if !hex_head.is_empty() {
                            ui.add_space(4.0);
                            Frame::NONE
                                .fill(p.field_bg)
                                .stroke(Stroke::new(1.0_f32, p.line))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::same(6))
                                .show(ui, |ui| {
                                    let mut hex_str = hex_head.as_str();
                                    egui::ScrollArea::both().max_height(260.0).show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(&mut hex_str)
                                                .font(egui::TextStyle::Monospace)
                                                .desired_width(f32::INFINITY)
                                                .frame(false),
                                        );
                                    });
                                });
                        }
                    }
                }
            }
        });
    }

    // ─── 7. SEGMENTED STATUS BAR ───────────────────────────────────────────────
    fn render_status_bar(&mut self, ctx: &egui::Context, p: ThemePalette) {
        egui::TopBottomPanel::bottom("rustrar_status_bar")
            .exact_height(24.0)
            .frame(
                Frame::NONE
                    .fill(p.frame)
                    .stroke(Stroke::new(1.0_f32, p.line))
                    .inner_margin(Margin::symmetric(8, 2)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;

                    if let Some(ref listing) = self.listing {
                        let visible = self.visible_archive_rows();
                        let folders = visible.iter().filter(|r| r.entry.is_dir).count();
                        let files = visible.len().saturating_sub(folders);
                        ui.label(
                            RichText::new(self.i18n.tf(
                                "statusArchiveCounts",
                                &[
                                    ("visible", visible.len().to_string()),
                                    ("files", files.to_string()),
                                    ("folders", folders.to_string()),
                                ],
                            ))
                            .size(11.0)
                            .color(p.text_muted),
                        );

                        if !self.selected_paths.is_empty() {
                            let sel_bytes: u64 = listing
                                .entries
                                .iter()
                                .filter(|e| self.selected_paths.contains(&e.path))
                                .map(|e| e.size)
                                .sum();
                            ui.separator();
                            ui.label(
                                RichText::new(self.i18n.tf(
                                    "statusSelected",
                                    &[
                                        ("count", self.selected_paths.len().to_string()),
                                        ("size", format_bytes(sel_bytes)),
                                    ],
                                ))
                                .size(11.0)
                                .color(p.signal),
                            );
                        }

                        ui.separator();
                        ui.label(
                            RichText::new(self.i18n.tf(
                                "statusArchiveSizes",
                                &[
                                    ("archive", format_bytes(listing.archive_size)),
                                    ("uncompressed", format_bytes(listing.total_uncompressed)),
                                ],
                            ))
                            .size(11.0)
                            .color(p.text_subtle),
                        );
                    } else if self.disk_path.is_some() {
                        let items = self.visible_disk_items();
                        ui.label(
                            RichText::new(
                                self.i18n
                                    .tf("statusDiskCount", &[("count", items.len().to_string())]),
                            )
                            .size(11.0)
                            .color(p.text_muted),
                        );
                        if !self.selected_paths.is_empty() {
                            let sel_bytes: u64 = items
                                .iter()
                                .filter(|d| self.selected_paths.contains(&d.path_str))
                                .map(|d| d.size)
                                .sum();
                            ui.separator();
                            ui.label(
                                RichText::new(self.i18n.tf(
                                    "statusSelected",
                                    &[
                                        ("count", self.selected_paths.len().to_string()),
                                        ("size", format_bytes(sel_bytes)),
                                    ],
                                ))
                                .size(11.0)
                                .color(p.signal),
                            );
                        }
                    } else {
                        ui.label(RichText::new(self.i18n.t("ready")).size(11.0).color(p.text_muted));
                    }

                    // Right-aligned: Theme switcher + Compression Mode badge
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Quick theme selector
                        let theme_name = p.name;
                        ui.menu_button(
                            RichText::new(format!("● {theme_name}"))
                                .size(11.0)
                                .color(p.signal),
                            |ui| {
                                for t in THEMES {
                                    let active = self.prefs.theme == t.id;
                                    let lbl = if t.is_featured {
                                        format!("{} ★", t.name)
                                    } else {
                                        t.name.to_owned()
                                    };
                                    if ui
                                        .selectable_label(
                                            active,
                                            RichText::new(lbl).color(if active {
                                                p.signal
                                            } else {
                                                p.text
                                            }),
                                        )
                                        .clicked()
                                    {
                                        self.prefs.theme = t.id;
                                        self.prefs.save();
                                        ui.close_menu();
                                    }
                                }
                            },
                        );

                        ui.separator();

                        // Clickable compression mode pill -> opens Settings
                        let comp_text = if self.prefs.compression.mode == CompressionMode::Auto {
                            format!(
                                "{}: {}",
                                self.i18n.t("compressionShort"),
                                self.i18n.t("presetAuto")
                            )
                        } else {
                            let eff = self.prefs.compression.resolve_effective();
                            let solid_tag = if eff.solid { " · Solid" } else { "" };
                            format!(
                                "{}: {} · {:?}{solid_tag}",
                                self.i18n.t("compressionShort"),
                                eff.format.label(),
                                eff.level
                            )
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(comp_text).size(11.0).color(p.text_muted),
                                )
                                .frame(false),
                            )
                            .on_hover_text(self.i18n.t("compressionSettings"))
                            .clicked()
                        {
                            self.settings_dlg.open = true;
                        }
                    });
                });
            });
    }

    // ─── 8. DRAG-AND-DROP OVERLAY ──────────────────────────────────────────────
    fn render_drop_overlay(&self, ctx: &egui::Context, p: ThemePalette) {
        let screen = ctx.screen_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("drop_overlay"),
        ));
        painter.rect_filled(
            screen,
            0.0,
            Color32::from_rgba_unmultiplied(p.frame.r(), p.frame.g(), p.frame.b(), 210),
        );
        let inset = screen.shrink(24.0);
        painter.rect_stroke(
            inset,
            CornerRadius::same(8),
            Stroke::new(2.0_f32, p.signal),
            egui::StrokeKind::Inside,
        );
        let msg = if self.listing.is_some() {
            self.i18n.t("dropActiveMessage")
        } else {
            self.i18n.t("dropEmptyMessage")
        };
        painter.text(
            screen.center(),
            egui::Align2::CENTER_CENTER,
            msg,
            egui::FontId::proportional(16.0),
            p.text,
        );
    }
}

enum ArchiveRowAction {
    OpenDir(String),
    Preview(ArchiveEntry),
    ExtractSmart,
    ExtractHere,
    ExtractDialog,
    AddFiles,
    Rename(String),
    Delete,
    CopyPath(String),
    Convert,
    Test,
    SelectAll,
    Refresh,
}

enum DiskRowAction {
    OpenDir(PathBuf),
    OpenArchive(PathBuf),
    ExtractSmart(PathBuf),
    ExtractHere(PathBuf),
    CompressSelected,
    CopyPath(String),
    RevealExplorer(PathBuf),
    PickArchive,
    SelectAll,
    Refresh,
}

fn draw_icon(ui: &mut egui::Ui, tex: &Option<egui::TextureHandle>, is_dir: bool, p: ThemePalette) {
    match tex {
        Some(t) => {
            ui.add(egui::Image::new(t).fit_to_exact_size(Vec2::splat(16.0)));
        }
        None => {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            ui.painter().rect_filled(
                r.shrink(2.0),
                2.0,
                if is_dir { p.warn } else { p.text_subtle },
            );
        }
    }
}

fn menu_item(ui: &mut egui::Ui, label: &str, shortcut: &str) -> bool {
    let text = if shortcut.is_empty() {
        label.to_owned()
    } else {
        format!("{label}   ({shortcut})")
    };
    ui.add(egui::Button::new(text).frame(false).min_size(Vec2::new(190.0, 22.0)))
        .clicked()
}

fn ribbon_btn(ui: &mut egui::Ui, label: &str, primary: bool, p: ThemePalette) -> egui::Response {
    let text = if primary {
        RichText::new(label).size(12.0).strong().color(p.on_signal)
    } else {
        RichText::new(label).size(12.0).color(p.text)
    };
    let btn = egui::Button::new(text)
        .fill(if primary { p.signal } else { p.surface })
        .stroke(Stroke::new(1.0_f32, if primary { p.signal } else { p.line }))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(0.0, 26.0));
    ui.add(btn)
}

fn sidebar_heading(ui: &mut egui::Ui, text: &str, p: ThemePalette) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .strong()
            .color(p.text_subtle),
    );
    ui.add_space(3.0);
}

fn sidebar_row(
    ui: &mut egui::Ui,
    label: &str,
    badge: Option<&str>,
    active: bool,
    p: ThemePalette,
) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if active {
            p.selected
        } else if resp.hovered() {
            p.hover
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, CornerRadius::same(4), fill);
        }
        if active {
            let accent = Rect::from_min_size(
                Pos2::new(rect.min.x, rect.min.y + 4.0),
                Vec2::new(2.5, rect.height() - 8.0),
            );
            ui.painter().rect_filled(accent, 1.0, p.signal);
        }
        let text_col = if active { p.text } else { p.text_muted };
        ui.painter().text(
            Pos2::new(rect.min.x + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label,
            egui::FontId::proportional(12.0),
            text_col,
        );
        if let Some(b) = badge {
            ui.painter().text(
                Pos2::new(rect.max.x - 8.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                b,
                egui::FontId::monospace(10.5),
                p.text_subtle,
            );
        }
    }
    resp
}
