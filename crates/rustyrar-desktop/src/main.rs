#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod context_menu;
mod dialogs;
mod file_assoc;
mod i18n;
mod icons;
mod prefs;
mod state;
mod theme;
mod ui;
mod updater;
mod win32;

use crate::state::{RustRarApp, StartupAction};
use std::path::PathBuf;
use std::sync::Arc;

const APP_ICON_PNG: &[u8] = include_bytes!("../icons/128x128.png");

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?;
    let rgba = img.to_rgba8();
    let (width, height) = rgba.dimensions();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

fn parse_cli_args() -> (Option<PathBuf>, Option<StartupAction>) {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        return (None, None);
    }

    // `rustyrar-desktop extract --here|--smart|--to-folder <archive>`
    if args[0].eq_ignore_ascii_case("extract") && args.len() >= 3 {
        let mode = args[1].as_str();
        let archive = PathBuf::from(&args[2]);
        let action = match mode {
            "--here" => Some(StartupAction::ExtractHere {
                archive_path: archive,
            }),
            "--smart" => Some(StartupAction::ExtractSmart {
                archive_path: archive,
            }),
            "--to-folder" => Some(StartupAction::ExtractToFolder {
                archive_path: archive,
            }),
            _ => None,
        };
        if action.is_some() {
            return (None, action);
        }
    }

    // `rustyrar-desktop create <output_path> <input1> [input2...]`
    if args[0].eq_ignore_ascii_case("create") && args.len() >= 3 {
        let output_path = PathBuf::from(&args[1]);
        let inputs: Vec<PathBuf> = args[2..].iter().map(PathBuf::from).collect();
        return (
            None,
            Some(StartupAction::CreateArchive {
                output_path,
                inputs,
            }),
        );
    }

    // `rustyrar-desktop <archive_path>` (opened via file association or Explorer "Open with RustRAR")
    let candidate = PathBuf::from(&args[0]);
    if candidate.exists() {
        return (Some(candidate), None);
    }

    (None, None)
}

fn main() -> eframe::Result<()> {
    #[cfg(windows)]
    win32::install_panic_hook();

    let (startup_archive, startup_action) = parse_cli_args();
    let standalone = startup_action.is_some();

    let mut viewport = egui::ViewportBuilder::default()
        .with_decorations(true)
        .with_drag_and_drop(true);

    if standalone {
        viewport = viewport
            .with_title("RustRAR")
            .with_inner_size([468.0, 230.0])
            .with_min_inner_size([420.0, 200.0])
            .with_resizable(false);
    } else {
        viewport = viewport
            .with_title(format!("RustRAR v{}", env!("CARGO_PKG_VERSION")))
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([860.0, 540.0]);
    }

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        hardware_acceleration: eframe::HardwareAcceleration::Preferred,
        vsync: true,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "RustRAR",
        options,
        Box::new(move |cc| {
            Ok(Box::new(RustRarApp::new(
                cc,
                startup_archive,
                startup_action,
            )))
        }),
    )
}
