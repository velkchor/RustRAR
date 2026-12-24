use crate::context_menu::{self, ContextMenuStatus};
use crate::file_assoc::{self, FileAssocStatus};
use crate::i18n::I18n;
use crate::prefs::{methods_for_format, AppPrefs};
use crate::theme::ThemeId;
use base64::Engine;
use chrono::{DateTime, Local};
use rustyrar_core::{
    benchmark_compression, convert_archive, create_archive, detect_by_extension, diff_archives,
    edit_archive, extract_archive, get_archive_comment, hash_archive_entry, join_split_archive,
    list_archive, preview_entry, test_archive, ArchiveCommentInfo, ArchiveDiffReport, ArchiveEntry,
    ArchiveFormat, ArchiveListing, BenchmarkReport, CancelToken, CompressionLevel,
    CompressionMethodChoice, ConvertOptions, CreateOptions, DiffStatus, EditArchiveOptions,
    EntryHashes, ExtractOptions, ExtractTarget, OperationSummary, PreviewContent,
    ProgressTracker, RustyRarError, TestSummary,
};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone)]
pub enum StartupAction {
    ExtractHere { archive_path: PathBuf },
    ExtractToFolder { archive_path: PathBuf },
    ExtractSmart { archive_path: PathBuf },
    CreateArchive { output_path: PathBuf, inputs: Vec<PathBuf> },
}

#[derive(Debug, Clone)]
pub struct DiskItem {
    pub path: PathBuf,
    pub path_str: String,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub is_archive: bool,
    pub modified: Option<String>,
}

#[derive(Debug, Clone)]
pub struct QuickPlace {
    pub id: &'static str,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct DisplayArchiveRow {
    pub entry: ArchiveEntry,
}

#[derive(Debug, Clone)]
pub struct HistoryFrame {
    pub is_archive: bool,
    pub path: PathBuf,
    pub sub_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortField {
    Name,
    Size,
    Packed,
    Ratio,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDir {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryFilter {
    All,
    Folders,
    Files,
    Encrypted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobPostAction {
    None,
    OpenCreated,
    ReloadArchive,
}

#[derive(Debug, Clone)]
pub struct JobOutcome {
    pub operation: String,
    pub ok: bool,
    pub cancelled: bool,
    pub summary: Option<OperationSummary>,
    pub test_summary: Option<TestSummary>,
    pub error: Option<String>,
    pub error_code: Option<&'static str>,
    pub post_action: JobPostAction,
}

pub struct ActiveJob {
    pub operation: String,
    pub source_label: String,
    pub dest_label: String,
    pub cancel: CancelToken,
    pub tracker: Arc<ProgressTracker>,
    pub rx: Receiver<JobOutcome>,
    pub archive_path_for_pw: Option<PathBuf>,
    pub retry_pw_action: PendingPasswordAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitPreset {
    Off,
    Mb10,
    Mb25,
    Mb100,
    Mb700,
    Gb4,
    Custom,
}

impl SplitPreset {
    pub fn resolve_bytes(self, custom_mb: &str) -> Option<u64> {
        let mb = match self {
            Self::Off => return None,
            Self::Mb10 => 10.0,
            Self::Mb25 => 25.0,
            Self::Mb100 => 100.0,
            Self::Mb700 => 700.0,
            Self::Gb4 => 4096.0,
            Self::Custom => custom_mb.trim().parse::<f64>().ok()?,
        };
        if !mb.is_finite() || mb <= 0.0 {
            return None;
        }
        Some(((mb * 1024.0 * 1024.0).round() as u64).max(64 * 1024))
    }
}

pub struct CreateDialogState {
    pub open: bool,
    pub inputs: Vec<PathBuf>,
    pub format: ArchiveFormat,
    pub method: CompressionMethodChoice,
    pub level: CompressionLevel,
    pub solid: bool,
    pub split: SplitPreset,
    pub custom_split_mb: String,
    pub output_path: String,
    pub encrypt: bool,
    pub password: String,
    pub threads: String,
    pub error: Option<String>,
}

impl Default for CreateDialogState {
    fn default() -> Self {
        Self {
            open: false,
            inputs: Vec::new(),
            format: ArchiveFormat::Zip,
            method: CompressionMethodChoice::Auto,
            level: CompressionLevel::Normal,
            solid: false,
            split: SplitPreset::Off,
            custom_split_mb: "100".to_owned(),
            output_path: String::new(),
            encrypt: false,
            password: String::new(),
            threads: "0".to_owned(),
            error: None,
        }
    }
}

pub struct ConvertDialogState {
    pub open: bool,
    pub format: ArchiveFormat,
    pub method: CompressionMethodChoice,
    pub level: CompressionLevel,
    pub solid: bool,
    pub split: SplitPreset,
    pub custom_split_mb: String,
    pub output_path: String,
    pub encrypt: bool,
    pub password: String,
    pub threads: String,
    pub error: Option<String>,
}

impl Default for ConvertDialogState {
    fn default() -> Self {
        Self {
            open: false,
            format: ArchiveFormat::SevenZ,
            method: CompressionMethodChoice::Lzma2,
            level: CompressionLevel::Maximum,
            solid: true,
            split: SplitPreset::Off,
            custom_split_mb: "100".to_owned(),
            output_path: String::new(),
            encrypt: false,
            password: String::new(),
            threads: "0".to_owned(),
            error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractModeChoice {
    Smart,
    ToFolder,
    Here,
    Custom,
}

pub struct ExtractDialogState {
    pub open: bool,
    pub mode: ExtractModeChoice,
    pub custom_dir: String,
    pub overwrite: bool,
    pub password: String,
}

impl Default for ExtractDialogState {
    fn default() -> Self {
        Self {
            open: false,
            mode: ExtractModeChoice::Smart,
            custom_dir: String::new(),
            overwrite: true,
            password: String::new(),
        }
    }
}

pub struct DiffDialogState {
    pub open: bool,
    pub left_path: String,
    pub right_path: String,
    pub filter: Option<DiffStatus>,
    pub loading: bool,
    pub error: Option<String>,
    pub report: Option<ArchiveDiffReport>,
    pub rx: Option<Receiver<Result<ArchiveDiffReport, String>>>,
}

impl Default for DiffDialogState {
    fn default() -> Self {
        Self {
            open: false,
            left_path: String::new(),
            right_path: String::new(),
            filter: None,
            loading: false,
            error: None,
            report: None,
            rx: None,
        }
    }
}

pub struct BenchmarkDialogState {
    pub open: bool,
    pub inputs: Vec<PathBuf>,
    pub level: CompressionLevel,
    pub running: bool,
    pub error: Option<String>,
    pub report: Option<BenchmarkReport>,
    pub rx: Option<Receiver<Result<BenchmarkReport, String>>>,
}

impl Default for BenchmarkDialogState {
    fn default() -> Self {
        Self {
            open: false,
            inputs: Vec::new(),
            level: CompressionLevel::Normal,
            running: false,
            error: None,
            report: None,
            rx: None,
        }
    }
}

#[derive(Default)]
pub struct CommentDialogState {
    pub open: bool,
    pub draft: String,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct RenameDialogState {
    pub open: bool,
    pub old_path: String,
    pub new_path: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingPasswordAction {
    Open,
    ExtractFolder,
    ExtractHere,
    ExtractSmart,
}

pub struct PasswordDialogState {
    pub open: bool,
    pub archive_path: PathBuf,
    pub action: PendingPasswordAction,
    pub password: String,
    pub error: Option<String>,
}

impl Default for PasswordDialogState {
    fn default() -> Self {
        Self {
            open: false,
            archive_path: PathBuf::new(),
            action: PendingPasswordAction::Open,
            password: String::new(),
            error: None,
        }
    }
}

pub struct SettingsDialogState {
    pub open: bool,
    pub ctx_status: ContextMenuStatus,
    pub fa_status: FileAssocStatus,
    pub selected_exts: HashSet<String>,
    pub ctx_error: Option<String>,
    pub assoc_error: Option<String>,
    pub assoc_saved: bool,
}

pub struct RustRarApp {
    pub prefs: AppPrefs,
    pub i18n: I18n,
    pub applied_theme: Option<ThemeId>,
    pub last_window_title: String,
    pub quick_places: Vec<QuickPlace>,
    pub icons: crate::icons::IconCache,

    // Explorer state
    pub listing: Option<ArchiveListing>,
    pub archive_sub_path: String,
    pub archive_password: Option<String>,
    pub archive_comment: Option<ArchiveCommentInfo>,
    pub disk_path: Option<PathBuf>,
    pub disk_items: Vec<DiskItem>,

    pub history: Vec<HistoryFrame>,
    pub history_idx: isize,

    pub search_query: String,
    pub focus_search_next: bool,
    pub editing_address: bool,
    pub address_draft: String,
    pub focus_address_next: bool,

    pub entry_filter: EntryFilter,
    pub sort_field: SortField,
    pub sort_dir: SortDir,
    pub selected_paths: HashSet<String>,
    pub focused_path: Option<String>,
    pub last_anchor: Option<String>,
    pub sidebar_collapsed: bool,

    // Preview & hashes
    pub preview_open: bool,
    pub preview_entry: Option<ArchiveEntry>,
    pub preview_content: Option<PreviewContent>,
    pub preview_texture: Option<egui::TextureHandle>,
    pub preview_loading: bool,
    pub preview_error: Option<String>,
    pub preview_rx: Option<Receiver<Result<PreviewContent, String>>>,
    pub entry_hashes: Option<EntryHashes>,
    pub hashes_loading: bool,
    pub hashes_error: Option<String>,
    pub hashes_rx: Option<Receiver<Result<EntryHashes, String>>>,
    pub copied_notice: Option<(String, f64)>,

    // Active / recent background job
    pub standalone_mode: bool,
    pub active_job: Option<ActiveJob>,
    pub last_outcome: Option<JobOutcome>,
    pub banner_error: Option<String>,

    // Dialogs
    pub create_dlg: CreateDialogState,
    pub convert_dlg: ConvertDialogState,
    pub extract_dlg: ExtractDialogState,
    pub diff_dlg: DiffDialogState,
    pub bench_dlg: BenchmarkDialogState,
    pub comment_dlg: CommentDialogState,
    pub rename_dlg: RenameDialogState,
    pub delete_confirm_open: bool,
    pub pw_dlg: PasswordDialogState,
    pub settings_dlg: SettingsDialogState,

    // Auto-updater
    pub update_info: Option<crate::updater::UpdateInfo>,
    pub update_checking: bool,
    pub update_installing: bool,
    pub update_error: Option<String>,
    pub update_rx: Option<Receiver<Result<crate::updater::UpdateInfo, String>>>,
    pub update_dl_rx: Option<Receiver<Result<(), String>>>,
}

impl RustRarApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        startup_archive: Option<PathBuf>,
        startup_action: Option<StartupAction>,
    ) -> Self {
        crate::win32::install_native_fonts(&cc.egui_ctx);
        let prefs = AppPrefs::load();
        crate::theme::apply_theme(&cc.egui_ctx, prefs.theme);
        let i18n = I18n::new(&prefs.language);

        let ctx_status = context_menu::status();
        let fa_status = file_assoc::status();
        let selected_exts: HashSet<String> =
            fa_status.registered_extensions.iter().cloned().collect();

        let quick_places = collect_quick_places();
        let standalone_mode = startup_action.is_some();

        let mut app = Self {
            prefs,
            i18n,
            applied_theme: None,
            last_window_title: String::new(),
            quick_places,
            icons: crate::icons::IconCache::default(),
            listing: None,
            archive_sub_path: String::new(),
            archive_password: None,
            archive_comment: None,
            disk_path: None,
            disk_items: Vec::new(),
            history: Vec::new(),
            history_idx: -1,
            search_query: String::new(),
            focus_search_next: false,
            editing_address: false,
            address_draft: String::new(),
            focus_address_next: false,
            entry_filter: EntryFilter::All,
            sort_field: SortField::Name,
            sort_dir: SortDir::Asc,
            selected_paths: HashSet::new(),
            focused_path: None,
            last_anchor: None,
            sidebar_collapsed: false,
            preview_open: false,
            preview_entry: None,
            preview_content: None,
            preview_texture: None,
            preview_loading: false,
            preview_error: None,
            preview_rx: None,
            entry_hashes: None,
            hashes_loading: false,
            hashes_error: None,
            hashes_rx: None,
            copied_notice: None,
            standalone_mode,
            active_job: None,
            last_outcome: None,
            banner_error: None,
            create_dlg: CreateDialogState::default(),
            convert_dlg: ConvertDialogState::default(),
            extract_dlg: ExtractDialogState::default(),
            diff_dlg: DiffDialogState::default(),
            bench_dlg: BenchmarkDialogState::default(),
            comment_dlg: CommentDialogState::default(),
            rename_dlg: RenameDialogState::default(),
            delete_confirm_open: false,
            pw_dlg: PasswordDialogState::default(),
            settings_dlg: SettingsDialogState {
                open: false,
                ctx_status,
                fa_status,
                selected_exts,
                ctx_error: None,
                assoc_error: None,
                assoc_saved: false,
            },
            update_info: None,
            update_checking: false,
            update_installing: false,
            update_error: None,
            update_rx: None,
            update_dl_rx: None,
        };

        if let Some(action) = startup_action {
            match action {
                StartupAction::ExtractHere { archive_path } => {
                    if let Some(p) = archive_path.parent() {
                        app.open_disk_folder(p.to_path_buf(), false);
                    }
                    app.start_extract(
                        &cc.egui_ctx,
                        archive_path,
                        ExtractTarget::Here,
                        true,
                        None,
                        Vec::new(),
                    );
                }
                StartupAction::ExtractToFolder { archive_path } => {
                    if let Some(p) = archive_path.parent() {
                        app.open_disk_folder(p.to_path_buf(), false);
                    }
                    app.start_extract(
                        &cc.egui_ctx,
                        archive_path,
                        ExtractTarget::ToFolder,
                        true,
                        None,
                        Vec::new(),
                    );
                }
                StartupAction::ExtractSmart { archive_path } => {
                    if let Some(p) = archive_path.parent() {
                        app.open_disk_folder(p.to_path_buf(), false);
                    }
                    app.start_extract(
                        &cc.egui_ctx,
                        archive_path,
                        ExtractTarget::Smart,
                        true,
                        None,
                        Vec::new(),
                    );
                }
                StartupAction::CreateArchive {
                    output_path,
                    inputs,
                } => {
                    let eff = app.prefs.compression.resolve_effective();
                    let resolved_out = replace_archive_ext(&output_path, eff.format);
                    if let Some(p) = resolved_out.parent() {
                        app.open_disk_folder(p.to_path_buf(), false);
                    }
                    app.start_create(
                        &cc.egui_ctx,
                        CreateOptions {
                            inputs,
                            output_path: resolved_out,
                            format: eff.format,
                            level: eff.level,
                            method: eff.method,
                            password: None,
                            threads: eff.threads,
                            split_size_bytes: None,
                            solid: eff.solid,
                        },
                    );
                }
            }
        } else if let Some(arch) = startup_archive {
            app.open_archive(arch, None, true);
        } else if let Some(place) = app
            .quick_places
            .iter()
            .find(|p| p.id == "downloads")
            .or_else(|| app.quick_places.first())
            .cloned()
        {
            app.open_disk_folder(place.path, true);
        }

        if !app.standalone_mode {
            app.check_updates_background(&cc.egui_ctx, true);
        }

        app
    }

    pub fn is_split_archive(&self) -> bool {
        self.listing.as_ref().is_some_and(|l| {
            let s = l.archive_path.to_string_lossy();
            s.len() > 4
                && s.as_bytes()[s.len() - 4] == b'.'
                && s.as_bytes()[s.len() - 3..].iter().all(|b| b.is_ascii_digit())
        })
    }

    pub fn can_edit_archive(&self) -> bool {
        self.listing.as_ref().is_some_and(|l| {
            !self.is_split_archive()
                && matches!(
                    l.format,
                    ArchiveFormat::Zip
                        | ArchiveFormat::SevenZ
                        | ArchiveFormat::Tar
                        | ArchiveFormat::TarGz
                        | ArchiveFormat::TarBz2
                        | ArchiveFormat::TarXz
                        | ArchiveFormat::TarZst
                )
        })
    }

    pub fn can_go_back(&self) -> bool {
        self.history_idx > 0
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_idx >= 0 && (self.history_idx as usize) + 1 < self.history.len()
    }

    pub fn can_go_up(&self) -> bool {
        if self.listing.is_some() {
            !self.archive_sub_path.is_empty()
        } else if let Some(ref d) = self.disk_path {
            d.parent().is_some_and(|p| p != d)
        } else {
            false
        }
    }

    pub fn window_title(&self) -> String {
        if let Some(ref l) = self.listing {
            format!("{} — RustRAR", path_basename(&l.archive_path))
        } else if let Some(ref d) = self.disk_path {
            let name = path_basename(d);
            if name.is_empty() {
                format!("{} — RustRAR", d.display())
            } else {
                format!("{name} — RustRAR")
            }
        } else {
            "RustRAR v0.4.0".to_owned()
        }
    }

    fn push_history(&mut self, frame: HistoryFrame) {
        let next_idx = (self.history_idx + 1).max(0) as usize;
        self.history.truncate(next_idx);
        self.history.push(frame);
        self.history_idx = next_idx as isize;
    }

    pub fn open_disk_folder(&mut self, path: PathBuf, record: bool) {
        self.banner_error = None;
        match read_disk_directory(&path) {
            Ok(items) => {
                self.listing = None;
                self.archive_sub_path.clear();
                self.archive_password = None;
                self.archive_comment = None;
                self.preview_entry = None;
                self.preview_content = None;
                self.preview_texture = None;
                self.entry_hashes = None;
                self.disk_path = Some(path.clone());
                self.disk_items = items;
                self.selected_paths.clear();
                self.focused_path = None;
                self.last_anchor = None;
                self.search_query.clear();
                if record {
                    self.push_history(HistoryFrame {
                        is_archive: false,
                        path,
                        sub_path: String::new(),
                    });
                }
            }
            Err(err) => {
                self.banner_error = Some(err);
            }
        }
    }

    pub fn open_archive(&mut self, path: PathBuf, password: Option<String>, record: bool) {
        self.banner_error = None;
        let pw_ref = password.as_deref().filter(|s| !s.is_empty());
        match list_archive(&path, pw_ref) {
            Ok(data) => {
                let comment = get_archive_comment(&path, pw_ref).ok();
                self.listing = Some(data);
                self.archive_sub_path.clear();
                self.archive_password = password;
                self.archive_comment = comment;
                self.disk_path = None;
                self.disk_items.clear();
                self.selected_paths.clear();
                self.focused_path = None;
                self.last_anchor = None;
                self.preview_entry = None;
                self.preview_content = None;
                self.preview_texture = None;
                self.entry_hashes = None;
                self.entry_filter = EntryFilter::All;
                self.search_query.clear();
                self.prefs.record_recent(&path.to_string_lossy());
                if record {
                    self.push_history(HistoryFrame {
                        is_archive: true,
                        path,
                        sub_path: String::new(),
                    });
                }
            }
            Err(RustyRarError::PasswordRequired) => {
                self.pw_dlg = PasswordDialogState {
                    open: true,
                    archive_path: path,
                    action: PendingPasswordAction::Open,
                    password: String::new(),
                    error: None,
                };
            }
            Err(RustyRarError::InvalidPassword) => {
                self.pw_dlg = PasswordDialogState {
                    open: true,
                    archive_path: path,
                    action: PendingPasswordAction::Open,
                    password: String::new(),
                    error: Some(self.i18n.t("incorrectPasswordTryAgain").to_owned()),
                };
            }
            Err(err) => {
                self.banner_error = Some(err.to_string());
            }
        }
    }

    pub fn navigate_archive_sub_path(&mut self, sub: String) {
        let Some(ref l) = self.listing else {
            return;
        };
        let path = l.archive_path.clone();
        self.archive_sub_path = sub.clone();
        self.selected_paths.clear();
        self.focused_path = None;
        self.last_anchor = None;
        self.push_history(HistoryFrame {
            is_archive: true,
            path,
            sub_path: sub,
        });
    }

    pub fn go_back(&mut self) {
        if !self.can_go_back() {
            return;
        }
        self.history_idx -= 1;
        let frame = self.history[self.history_idx as usize].clone();
        self.restore_history_frame(frame);
    }

    pub fn go_forward(&mut self) {
        if !self.can_go_forward() {
            return;
        }
        self.history_idx += 1;
        let frame = self.history[self.history_idx as usize].clone();
        self.restore_history_frame(frame);
    }

    fn restore_history_frame(&mut self, frame: HistoryFrame) {
        if !frame.is_archive {
            self.open_disk_folder(frame.path, false);
        } else if self
            .listing
            .as_ref()
            .is_some_and(|l| l.archive_path == frame.path)
        {
            self.archive_sub_path = frame.sub_path;
            self.selected_paths.clear();
            self.focused_path = None;
        } else {
            let pw = self.archive_password.clone();
            let sub = frame.sub_path;
            self.open_archive(frame.path, pw, false);
            if !sub.is_empty() {
                self.archive_sub_path = sub;
            }
        }
    }

    pub fn go_up(&mut self) {
        if self.listing.is_some() {
            if self.archive_sub_path.is_empty() {
                return;
            }
            let mut parts: Vec<&str> = self
                .archive_sub_path
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            parts.pop();
            self.navigate_archive_sub_path(parts.join("/"));
        } else if let Some(ref d) = self.disk_path {
            if let Some(parent) = d.parent() {
                if parent != d {
                    self.open_disk_folder(parent.to_path_buf(), true);
                }
            }
        }
    }

    pub fn refresh_view(&mut self) {
        if let Some(ref l) = self.listing {
            let path = l.archive_path.clone();
            let pw = self.archive_password.clone();
            let sub = self.archive_sub_path.clone();
            self.open_archive(path, pw, false);
            if !sub.is_empty() {
                self.archive_sub_path = sub;
            }
        } else if let Some(ref d) = self.disk_path {
            self.open_disk_folder(d.clone(), false);
        }
    }

    pub fn visible_archive_rows(&self) -> Vec<DisplayArchiveRow> {
        let Some(ref listing) = self.listing else {
            return Vec::new();
        };
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut rows = Vec::new();

        if !q.is_empty() || self.entry_filter != EntryFilter::All {
            for e in &listing.entries {
                match self.entry_filter {
                    EntryFilter::Files if e.is_dir => continue,
                    EntryFilter::Folders if !e.is_dir => continue,
                    EntryFilter::Encrypted if !e.encrypted => continue,
                    _ => {}
                }
                if !q.is_empty()
                    && !e.path.to_ascii_lowercase().contains(&q)
                    && !e.name.to_ascii_lowercase().contains(&q)
                {
                    continue;
                }
                rows.push(DisplayArchiveRow { entry: e.clone() });
            }
        } else {
            let prefix = if self.archive_sub_path.is_empty() {
                String::new()
            } else {
                format!("{}/", self.archive_sub_path)
            };
            let mut seen_dirs = HashSet::new();
            for e in &listing.entries {
                let Some(rest) = e.path.strip_prefix(&prefix) else {
                    continue;
                };
                if rest.is_empty() {
                    continue;
                }
                if let Some(slash) = rest.find('/') {
                    let folder_name = &rest[..slash];
                    let folder_path = format!("{prefix}{folder_name}");
                    if seen_dirs.insert(folder_path.clone()) {
                        let real = listing
                            .entries
                            .iter()
                            .find(|x| x.path == folder_path && x.is_dir)
                            .cloned();
                        let entry = real.unwrap_or_else(|| ArchiveEntry {
                            path: folder_path,
                            name: folder_name.to_owned(),
                            parent: self.archive_sub_path.clone(),
                            is_dir: true,
                            size: 0,
                            compressed_size: None,
                            ratio: None,
                            modified: None,
                            encrypted: false,
                            method: None,
                            crc32: None,
                        });
                        rows.push(DisplayArchiveRow { entry });
                    }
                } else {
                    if e.is_dir {
                        seen_dirs.insert(e.path.clone());
                    }
                    rows.push(DisplayArchiveRow { entry: e.clone() });
                }
            }
        }

        let dir = self.sort_dir;
        let field = self.sort_field;
        rows.sort_by(|a, b| {
            if a.entry.is_dir != b.entry.is_dir {
                return if a.entry.is_dir {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            let ord = match field {
                SortField::Name => a
                    .entry
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.entry.name.to_ascii_lowercase()),
                SortField::Size => a.entry.size.cmp(&b.entry.size),
                SortField::Packed => a
                    .entry
                    .compressed_size
                    .unwrap_or(0)
                    .cmp(&b.entry.compressed_size.unwrap_or(0)),
                SortField::Ratio => a
                    .entry
                    .ratio
                    .unwrap_or(-1.0)
                    .total_cmp(&b.entry.ratio.unwrap_or(-1.0)),
                SortField::Modified => a
                    .entry
                    .modified
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.entry.modified.as_deref().unwrap_or("")),
            };
            if dir == SortDir::Asc { ord } else { ord.reverse() }
        });
        rows
    }

    pub fn visible_disk_items(&self) -> Vec<DiskItem> {
        let q = self.search_query.trim().to_ascii_lowercase();
        let mut items: Vec<DiskItem> = if q.is_empty() {
            self.disk_items.clone()
        } else {
            self.disk_items
                .iter()
                .filter(|d| d.name.to_ascii_lowercase().contains(&q))
                .cloned()
                .collect()
        };
        let dir = self.sort_dir;
        let field = self.sort_field;
        items.sort_by(|a, b| {
            if a.is_dir != b.is_dir {
                return if a.is_dir {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Greater
                };
            }
            let ord = match field {
                SortField::Size | SortField::Packed => a.size.cmp(&b.size),
                SortField::Modified => a
                    .modified
                    .as_deref()
                    .unwrap_or("")
                    .cmp(b.modified.as_deref().unwrap_or("")),
                _ => a
                    .name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase()),
            };
            if dir == SortDir::Asc { ord } else { ord.reverse() }
        });
        items
    }

    pub fn select_all(&mut self) {
        if self.listing.is_some() {
            let paths: HashSet<String> = self
                .visible_archive_rows()
                .into_iter()
                .map(|r| r.entry.path)
                .collect();
            self.selected_paths = paths;
        } else {
            let paths: HashSet<String> = self
                .visible_disk_items()
                .into_iter()
                .map(|d| d.path_str)
                .collect();
            self.selected_paths = paths;
        }
    }

    pub fn open_create_dialog(&mut self, initial_inputs: Vec<PathBuf>) {
        let eff = self.prefs.compression.resolve_effective();
        let out = if let Some(first) = initial_inputs.first() {
            default_output_for_input(first, eff.format)
        } else {
            String::new()
        };
        self.create_dlg = CreateDialogState {
            open: true,
            inputs: initial_inputs,
            format: eff.format,
            method: eff.method,
            level: eff.level,
            solid: eff.solid,
            split: SplitPreset::Off,
            custom_split_mb: "100".to_owned(),
            output_path: out,
            encrypt: false,
            password: String::new(),
            threads: eff.threads.to_string(),
            error: None,
        };
    }

    pub fn open_convert_dialog(&mut self) {
        let Some(ref listing) = self.listing else {
            return;
        };
        let (fmt, method, level, solid, threads) =
            if self.prefs.compression.mode == crate::prefs::CompressionMode::Custom {
                let eff = self.prefs.compression.resolve_effective();
                let safe_fmt = match eff.format {
                    ArchiveFormat::Gz
                    | ArchiveFormat::Bz2
                    | ArchiveFormat::Xz
                    | ArchiveFormat::Zst => ArchiveFormat::SevenZ,
                    other => other,
                };
                let allowed = methods_for_format(safe_fmt);
                let safe_method = if allowed.contains(&eff.method) {
                    eff.method
                } else {
                    allowed[0]
                };
                (
                    safe_fmt,
                    safe_method,
                    eff.level,
                    safe_fmt == ArchiveFormat::SevenZ && eff.solid,
                    eff.threads,
                )
            } else {
                (
                    ArchiveFormat::SevenZ,
                    CompressionMethodChoice::Lzma2,
                    CompressionLevel::Maximum,
                    true,
                    0,
                )
            };
        let out = replace_archive_ext(&listing.archive_path, fmt)
            .to_string_lossy()
            .into_owned();
        self.convert_dlg = ConvertDialogState {
            open: true,
            format: fmt,
            method,
            level,
            solid,
            split: SplitPreset::Off,
            custom_split_mb: "100".to_owned(),
            output_path: out,
            encrypt: false,
            password: String::new(),
            threads: threads.to_string(),
            error: None,
        };
    }

    pub fn open_extract_dialog(&mut self) {
        let Some(ref listing) = self.listing else {
            return;
        };
        let parent = listing
            .archive_path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.extract_dlg = ExtractDialogState {
            open: true,
            mode: ExtractModeChoice::Smart,
            custom_dir: parent,
            overwrite: true,
            password: String::new(),
        };
    }

    pub fn open_comment_dialog(&mut self) {
        if self.listing.is_none() {
            return;
        }
        self.comment_dlg = CommentDialogState {
            open: true,
            draft: self
                .archive_comment
                .as_ref()
                .and_then(|c| c.comment.clone())
                .unwrap_or_default(),
            error: None,
        };
    }

    pub fn open_diff_dialog(&mut self) {
        if let Some(ref l) = self.listing {
            self.diff_dlg.left_path = l.archive_path.to_string_lossy().into_owned();
        }
        self.diff_dlg.error = None;
        self.diff_dlg.open = true;
    }

    pub fn open_benchmark_dialog(&mut self) {
        if self.listing.is_none() && !self.selected_paths.is_empty() {
            self.bench_dlg.inputs = self.selected_paths.iter().map(PathBuf::from).collect();
        }
        self.bench_dlg.error = None;
        self.bench_dlg.open = true;
    }

    pub fn start_extract(
        &mut self,
        ctx: &egui::Context,
        archive_path: PathBuf,
        target: ExtractTarget,
        overwrite: bool,
        password: Option<String>,
        selected_entries: Vec<String>,
    ) {
        if self.active_job.is_some() {
            return;
        }
        self.last_outcome = None;
        self.banner_error = None;
        let cancel = CancelToken::new();
        let ctx_cb = ctx.clone();
        let tracker = Arc::new(ProgressTracker::new("extract", 0, 0, move |_| {
            ctx_cb.request_repaint();
        }));
        let (tx, rx) = mpsc::channel();
        let source_label = path_basename(&archive_path);
        let dest_label = match &target {
            ExtractTarget::Here => archive_path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ExtractTarget::Smart => self.i18n.t("smartExtract").to_owned(),
            ExtractTarget::ToFolder => strip_archive_ext(&source_label),
            ExtractTarget::Custom(p) => p.to_string_lossy().into_owned(),
        };
        let retry_pw_action = match &target {
            ExtractTarget::Here => PendingPasswordAction::ExtractHere,
            ExtractTarget::Smart => PendingPasswordAction::ExtractSmart,
            ExtractTarget::ToFolder | ExtractTarget::Custom(_) => {
                PendingPasswordAction::ExtractFolder
            }
        };
        let opts = ExtractOptions {
            archive_path: archive_path.clone(),
            target,
            password,
            selected_entries,
            overwrite,
        };
        let t_arc = Arc::clone(&tracker);
        let c_tok = cancel.clone();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = extract_archive(&opts, 0, &t_arc, &c_tok);
            let outcome = map_op_outcome("extract", res, JobPostAction::None);
            let _ = tx.send(outcome);
            ctx_done.request_repaint();
        });
        self.active_job = Some(ActiveJob {
            operation: "extract".to_owned(),
            source_label,
            dest_label,
            cancel,
            tracker,
            rx,
            archive_path_for_pw: Some(archive_path),
            retry_pw_action,
        });
    }

    pub fn start_create(&mut self, ctx: &egui::Context, opts: CreateOptions) {
        if self.active_job.is_some() {
            return;
        }
        self.last_outcome = None;
        self.banner_error = None;
        let cancel = CancelToken::new();
        let ctx_cb = ctx.clone();
        let tracker = Arc::new(ProgressTracker::new("create", 0, 0, move |_| {
            ctx_cb.request_repaint();
        }));
        let (tx, rx) = mpsc::channel();
        let source_label = path_basename(&opts.output_path);
        let dest_label = format!(
            "{} · {}",
            self.i18n
                .tf("itemCountLabel", &[("count", opts.inputs.len().to_string())]),
            opts.format.label()
        );
        let t_arc = Arc::clone(&tracker);
        let c_tok = cancel.clone();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = create_archive(&opts, &t_arc, &c_tok);
            let outcome = map_op_outcome("create", res, JobPostAction::OpenCreated);
            let _ = tx.send(outcome);
            ctx_done.request_repaint();
        });
        self.active_job = Some(ActiveJob {
            operation: "create".to_owned(),
            source_label,
            dest_label,
            cancel,
            tracker,
            rx,
            archive_path_for_pw: None,
            retry_pw_action: PendingPasswordAction::Open,
        });
    }

    pub fn start_convert(&mut self, ctx: &egui::Context, opts: ConvertOptions) {
        if self.active_job.is_some() {
            return;
        }
        self.last_outcome = None;
        self.banner_error = None;
        let cancel = CancelToken::new();
        let ctx_cb = ctx.clone();
        let tracker = Arc::new(ProgressTracker::new("convert", 0, 0, move |_| {
            ctx_cb.request_repaint();
        }));
        let (tx, rx) = mpsc::channel();
        let source_label = path_basename(&opts.source_path);
        let dest_label = format!(
            "{} · {}",
            path_basename(&opts.output_path),
            opts.target_format.label()
        );
        let t_arc = Arc::clone(&tracker);
        let c_tok = cancel.clone();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = convert_archive(&opts, &t_arc, &c_tok);
            let outcome = map_op_outcome("convert", res, JobPostAction::OpenCreated);
            let _ = tx.send(outcome);
            ctx_done.request_repaint();
        });
        self.active_job = Some(ActiveJob {
            operation: "convert".to_owned(),
            source_label,
            dest_label,
            cancel,
            tracker,
            rx,
            archive_path_for_pw: None,
            retry_pw_action: PendingPasswordAction::Open,
        });
    }

    pub fn start_edit(
        &mut self,
        ctx: &egui::Context,
        add_files: Vec<PathBuf>,
        delete_entries: Vec<String>,
        renames: Vec<(String, String)>,
        label: String,
    ) {
        if self.active_job.is_some() || !self.can_edit_archive() {
            return;
        }
        let Some(ref listing) = self.listing else {
            return;
        };
        let eff = self.prefs.compression.resolve_effective();
        let allowed = methods_for_format(listing.format);
        let method = if allowed.contains(&eff.method) {
            eff.method
        } else {
            allowed[0]
        };
        let opts = EditArchiveOptions {
            archive_path: listing.archive_path.clone(),
            password: self.archive_password.clone(),
            add_files,
            target_subpath: self.archive_sub_path.clone(),
            delete_entries,
            renames,
            level: eff.level,
            method,
        };
        self.last_outcome = None;
        self.banner_error = None;
        let cancel = CancelToken::new();
        let ctx_cb = ctx.clone();
        let tracker = Arc::new(ProgressTracker::new("edit", 0, 0, move |_| {
            ctx_cb.request_repaint();
        }));
        let (tx, rx) = mpsc::channel();
        let source_label = path_basename(&listing.archive_path);
        let t_arc = Arc::clone(&tracker);
        let c_tok = cancel.clone();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = edit_archive(&opts, &t_arc, &c_tok);
            let outcome = map_op_outcome("edit", res, JobPostAction::ReloadArchive);
            let _ = tx.send(outcome);
            ctx_done.request_repaint();
        });
        self.active_job = Some(ActiveJob {
            operation: "edit".to_owned(),
            source_label,
            dest_label: label,
            cancel,
            tracker,
            rx,
            archive_path_for_pw: None,
            retry_pw_action: PendingPasswordAction::Open,
        });
    }

    pub fn start_test(&mut self, ctx: &egui::Context) {
        if self.active_job.is_some() {
            return;
        }
        let Some(ref listing) = self.listing else {
            return;
        };
        self.last_outcome = None;
        self.banner_error = None;
        let archive_path = listing.archive_path.clone();
        let password = self.archive_password.clone();
        let cancel = CancelToken::new();
        let ctx_cb = ctx.clone();
        let tracker = Arc::new(ProgressTracker::new("test", 0, 0, move |_| {
            ctx_cb.request_repaint();
        }));
        let (tx, rx) = mpsc::channel();
        let source_label = path_basename(&archive_path);
        let dest_label = self.i18n.t("crcIntegrityCheck").to_owned();
        let t_arc = Arc::clone(&tracker);
        let c_tok = cancel.clone();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = test_archive(&archive_path, password.as_deref(), &t_arc, &c_tok);
            let outcome = match res {
                Ok(summary) => JobOutcome {
                    operation: "test".to_owned(),
                    ok: true,
                    cancelled: false,
                    summary: None,
                    test_summary: Some(summary),
                    error: None,
                    error_code: None,
                    post_action: JobPostAction::None,
                },
                Err(err) => err_to_outcome("test", err, JobPostAction::None),
            };
            let _ = tx.send(outcome);
            ctx_done.request_repaint();
        });
        self.active_job = Some(ActiveJob {
            operation: "test".to_owned(),
            source_label,
            dest_label,
            cancel,
            tracker,
            rx,
            archive_path_for_pw: self.listing.as_ref().map(|l| l.archive_path.clone()),
            retry_pw_action: PendingPasswordAction::Open,
        });
    }

    pub fn join_current_split(&mut self) {
        if !self.is_split_archive() {
            return;
        }
        let Some(ref listing) = self.listing else {
            return;
        };
        let base_name = path_basename(&listing.archive_path);
        let stripped = base_name
            .get(..base_name.len().saturating_sub(4))
            .unwrap_or("joined.zip");
        let default_dir = listing.archive_path.parent().unwrap_or(Path::new("."));
        if let Some(dest) = rfd::FileDialog::new()
            .set_title(self.i18n.t("joinSplit"))
            .set_directory(default_dir)
            .set_file_name(stripped)
            .save_file()
        {
            match join_split_archive(&listing.archive_path, &dest) {
                Ok(_) => {
                    let pw = self.archive_password.clone();
                    self.open_archive(dest, pw, true);
                }
                Err(err) => {
                    self.banner_error = Some(err.to_string());
                }
            }
        }
    }

    pub fn load_preview(&mut self, ctx: &egui::Context, entry: ArchiveEntry) {
        let Some(ref listing) = self.listing else {
            return;
        };
        self.preview_open = true;
        self.preview_entry = Some(entry.clone());
        self.preview_content = None;
        self.preview_texture = None;
        self.preview_error = None;
        self.entry_hashes = None;
        self.hashes_error = None;
        self.hashes_loading = false;
        self.hashes_rx = None;

        if entry.is_dir {
            self.preview_loading = false;
            return;
        }

        self.preview_loading = true;
        let arch = listing.archive_path.clone();
        let entry_path = entry.path;
        let pw = self.archive_password.clone();
        let (tx, rx) = mpsc::channel();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = preview_entry(&arch, &entry_path, pw.as_deref()).map_err(|e| e.to_string());
            let _ = tx.send(res);
            ctx_done.request_repaint();
        });
        self.preview_rx = Some(rx);
    }

    pub fn compute_hashes(&mut self, ctx: &egui::Context, entry: &ArchiveEntry) {
        let Some(ref listing) = self.listing else {
            return;
        };
        if entry.is_dir {
            return;
        }
        self.hashes_loading = true;
        self.hashes_error = None;
        let arch = listing.archive_path.clone();
        let entry_path = entry.path.clone();
        let pw = self.archive_password.clone();
        let (tx, rx) = mpsc::channel();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res =
                hash_archive_entry(&arch, &entry_path, pw.as_deref()).map_err(|e| e.to_string());
            let _ = tx.send(res);
            ctx_done.request_repaint();
        });
        self.hashes_rx = Some(rx);
    }

    pub fn run_diff(&mut self, ctx: &egui::Context) {
        let left = self.diff_dlg.left_path.trim().to_owned();
        let right = self.diff_dlg.right_path.trim().to_owned();
        if left.is_empty() || right.is_empty() {
            self.diff_dlg.error = Some(self.i18n.t("diffSelectBothErr").to_owned());
            return;
        }
        self.diff_dlg.loading = true;
        self.diff_dlg.error = None;
        self.diff_dlg.report = None;
        let left_pw = self
            .listing
            .as_ref()
            .filter(|l| l.archive_path.to_string_lossy() == left)
            .and_then(|_| self.archive_password.clone());
        let (tx, rx) = mpsc::channel();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = diff_archives(
                Path::new(&left),
                Path::new(&right),
                left_pw.as_deref(),
                None,
            )
            .map_err(|e| e.to_string());
            let _ = tx.send(res);
            ctx_done.request_repaint();
        });
        self.diff_dlg.rx = Some(rx);
    }

    pub fn run_benchmark(&mut self, ctx: &egui::Context) {
        if self.bench_dlg.inputs.is_empty() {
            self.bench_dlg.error = Some(self.i18n.t("errAddInput").to_owned());
            return;
        }
        self.bench_dlg.running = true;
        self.bench_dlg.error = None;
        self.bench_dlg.report = None;
        let inputs = self.bench_dlg.inputs.clone();
        let level = self.bench_dlg.level;
        let (tx, rx) = mpsc::channel();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let cancel = CancelToken::new();
            let res = benchmark_compression(&inputs, level, 0, &cancel).map_err(|e| e.to_string());
            let _ = tx.send(res);
            ctx_done.request_repaint();
        });
        self.bench_dlg.rx = Some(rx);
    }

    /// Poll all background worker channels each frame (non-blocking).
    pub fn poll_background_tasks(&mut self, ctx: &egui::Context) {
        if let Some(ref job) = self.active_job {
            if let Ok(outcome) = job.rx.try_recv() {
                let pw_arch = job.archive_path_for_pw.clone();
                let pw_action = job.retry_pw_action;
                self.active_job = None;
                let post = outcome.post_action;
                let need_pw = !outcome.ok
                    && matches!(
                        outcome.error_code,
                        Some("password_required" | "invalid_password")
                    );
                if outcome.ok {
                    match post {
                        JobPostAction::OpenCreated => {
                            if let Some(ref sum) = outcome.summary {
                                if !self.standalone_mode {
                                    self.open_archive(sum.output_path.clone(), None, true);
                                }
                            }
                        }
                        JobPostAction::ReloadArchive => {
                            self.refresh_view();
                        }
                        JobPostAction::None => {}
                    }
                } else if need_pw {
                    if let Some(arch) = pw_arch {
                        self.pw_dlg = PasswordDialogState {
                            open: true,
                            archive_path: arch,
                            action: pw_action,
                            password: String::new(),
                            error: if outcome.error_code == Some("invalid_password") {
                                Some(self.i18n.t("incorrectPassword").to_owned())
                            } else {
                                None
                            },
                        };
                    }
                }
                self.last_outcome = Some(outcome);
            }
        }

        if let Some(ref rx) = self.preview_rx {
            if let Ok(res) = rx.try_recv() {
                self.preview_rx = None;
                self.preview_loading = false;
                match res {
                    Ok(content) => {
                        if let PreviewContent::Image {
                            ref base64_data, ..
                        } = content
                        {
                            self.preview_texture = decode_image_texture(ctx, base64_data);
                        }
                        self.preview_content = Some(content);
                    }
                    Err(e) => self.preview_error = Some(e),
                }
            }
        }

        if let Some(ref rx) = self.hashes_rx {
            if let Ok(res) = rx.try_recv() {
                self.hashes_rx = None;
                self.hashes_loading = false;
                match res {
                    Ok(h) => self.entry_hashes = Some(h),
                    Err(e) => self.hashes_error = Some(e),
                }
            }
        }

        if let Some(ref rx) = self.diff_dlg.rx {
            if let Ok(res) = rx.try_recv() {
                self.diff_dlg.rx = None;
                self.diff_dlg.loading = false;
                match res {
                    Ok(r) => self.diff_dlg.report = Some(r),
                    Err(e) => self.diff_dlg.error = Some(e),
                }
            }
        }

        if let Some(ref rx) = self.bench_dlg.rx {
            if let Ok(res) = rx.try_recv() {
                self.bench_dlg.rx = None;
                self.bench_dlg.running = false;
                match res {
                    Ok(r) => self.bench_dlg.report = Some(r),
                    Err(e) => self.bench_dlg.error = Some(e),
                }
            }
        }

        if let Some(ref rx) = self.update_rx {
            if let Ok((silent, res)) = rx.try_recv().map(|r| (false, r)) {
                let _ = silent;
                self.update_rx = None;
                self.update_checking = false;
                match res {
                    Ok(info) => {
                        self.update_info = Some(info);
                        self.update_error = None;
                    }
                    Err(e) => {
                        // Do not bother the user on startup if offline
                        if self.settings_dlg.open {
                            self.update_error = Some(e);
                        }
                    }
                }
            }
        }

        if let Some(ref rx) = self.update_dl_rx {
            if let Ok(res) = rx.try_recv() {
                self.update_dl_rx = None;
                self.update_installing = false;
                match res {
                    Ok(()) => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(e) => {
                        self.update_error = Some(e);
                    }
                }
            }
        }
    }

    pub fn check_updates_background(&mut self, ctx: &egui::Context, silent: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        if !silent {
            self.update_error = None;
        }
        let (tx, rx) = mpsc::channel();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = crate::updater::check_for_update();
            let _ = tx.send(res);
            ctx_done.request_repaint();
        });
        self.update_rx = Some(rx);
    }

    pub fn install_update_now(&mut self, ctx: &egui::Context) {
        if self.update_installing {
            return;
        }
        let Some(ref info) = self.update_info else {
            return;
        };
        let (Some(url), Some(name)) = (info.installer_url.clone(), info.installer_name.clone()) else {
            crate::updater::open_release_url(&info.release_url);
            return;
        };
        self.update_installing = true;
        self.update_error = None;
        let (tx, rx) = mpsc::channel();
        let ctx_done = ctx.clone();
        thread::spawn(move || {
            let res = crate::updater::download_and_launch_installer(&url, &name);
            let _ = tx.send(res);
            ctx_done.request_repaint();
        });
        self.update_dl_rx = Some(rx);
    }
}

fn decode_image_texture(ctx: &egui::Context, b64: &str) -> Option<egui::TextureHandle> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture("preview-img", color_img, egui::TextureOptions::LINEAR))
}

fn map_op_outcome(
    op: &str,
    res: Result<OperationSummary, RustyRarError>,
    post_action: JobPostAction,
) -> JobOutcome {
    match res {
        Ok(summary) => JobOutcome {
            operation: op.to_owned(),
            ok: true,
            cancelled: false,
            summary: Some(summary),
            test_summary: None,
            error: None,
            error_code: None,
            post_action,
        },
        Err(err) => err_to_outcome(op, err, post_action),
    }
}

fn err_to_outcome(op: &str, err: RustyRarError, post_action: JobPostAction) -> JobOutcome {
    let cancelled = matches!(err, RustyRarError::Cancelled);
    let code = match &err {
        RustyRarError::PasswordRequired => Some("password_required"),
        RustyRarError::InvalidPassword => Some("invalid_password"),
        RustyRarError::Cancelled => Some("cancelled"),
        _ => Some("operation_failed"),
    };
    JobOutcome {
        operation: op.to_owned(),
        ok: false,
        cancelled,
        summary: None,
        test_summary: None,
        error: Some(err.to_string()),
        error_code: code,
        post_action,
    }
}

fn collect_quick_places() -> Vec<QuickPlace> {
    let mut out = Vec::new();
    if let Some(p) = dirs::home_dir() {
        out.push(QuickPlace { id: "home", path: p });
    }
    if let Some(p) = dirs::desktop_dir() {
        out.push(QuickPlace {
            id: "desktop",
            path: p,
        });
    }
    if let Some(p) = dirs::download_dir() {
        out.push(QuickPlace {
            id: "downloads",
            path: p,
        });
    }
    if let Some(p) = dirs::document_dir() {
        out.push(QuickPlace {
            id: "documents",
            path: p,
        });
    }
    out
}

pub fn read_disk_directory(dir: &Path) -> Result<Vec<DiskItem>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let is_dir = meta.is_dir();
        let name = entry.file_name().to_string_lossy().into_owned();
        let modified = meta.modified().ok().map(|st| {
            let dt: DateTime<Local> = st.into();
            dt.format("%Y-%m-%d %H:%M").to_string()
        });
        let is_archive = !is_dir && is_archive_path(&p);
        out.push(DiskItem {
            path_str: p.to_string_lossy().into_owned(),
            path: p,
            name,
            is_dir,
            size: if is_dir { 0 } else { meta.len() },
            is_archive,
            modified,
        });
    }
    Ok(out)
}

pub fn is_archive_path(path: &Path) -> bool {
    if detect_by_extension(path).is_ok() {
        return true;
    }
    let s = path.to_string_lossy();
    s.len() > 4
        && s.as_bytes()[s.len() - 4] == b'.'
        && s.as_bytes()[s.len() - 3..].iter().all(|b| b.is_ascii_digit())
}

pub fn path_basename(path: &Path) -> String {
    path.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

pub fn strip_archive_ext(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    for ext in [
        ".tar.gz", ".tar.bz2", ".tar.xz", ".tar.zst", ".tgz", ".tbz2", ".tbz", ".txz", ".tzst",
        ".zip", ".7z", ".rar", ".tar", ".gz", ".bz2", ".xz", ".zst", ".iso",
    ] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return name[..name.len() - ext.len()].to_owned();
        }
    }
    if name.len() > 4
        && name.as_bytes()[name.len() - 4] == b'.'
        && name.as_bytes()[name.len() - 3..]
            .iter()
            .all(|b| b.is_ascii_digit())
    {
        return strip_archive_ext(&name[..name.len() - 4]);
    }
    name.to_owned()
}

pub fn default_output_for_input(first: &Path, fmt: ArchiveFormat) -> String {
    let parent = first.parent().unwrap_or(Path::new("."));
    let stem = first
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "archive".to_owned());
    parent
        .join(format!("{stem}.{}", fmt.extension()))
        .to_string_lossy()
        .into_owned()
}

pub fn replace_archive_ext(path: &Path, fmt: ArchiveFormat) -> PathBuf {
    let parent = path.parent().unwrap_or(Path::new("."));
    let stem = strip_archive_ext(&path_basename(path));
    parent.join(format!("{stem}.{}", fmt.extension()))
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}

pub fn pick_archive_file(title: &str, filter_name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(
            filter_name,
            &[
                "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "tbz2", "tbz", "xz", "txz", "zst",
                "tzst", "iso", "001",
            ],
        )
        .pick_file()
}
