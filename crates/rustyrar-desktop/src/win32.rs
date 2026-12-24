use egui::{Color32, FontData, FontDefinitions, FontFamily};
use std::path::Path;
use std::sync::Arc;

#[cfg(windows)]
pub fn apply_win32_titlebar_theme(
    frame: &eframe::Frame,
    caption_bg: Color32,
    caption_text: Color32,
    border_col: Color32,
    is_dark: bool,
) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = frame.window_handle() else {
        return;
    };
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return;
    };
    let hwnd = win32.hwnd.get() as *mut core::ffi::c_void;

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut core::ffi::c_void,
            dw_attribute: u32,
            pv_attribute: *const core::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    let to_colorref = |c: Color32| -> u32 {
        (u32::from(c.b()) << 16) | (u32::from(c.g()) << 8) | u32::from(c.r())
    };

    let dark: u32 = if is_dark { 1 } else { 0 };
    let corner: u32 = 2; // DWMWCP_ROUND
    let cap_bg = to_colorref(caption_bg);
    let cap_txt = to_colorref(caption_text);
    let border = to_colorref(border_col);

    unsafe {
        // DWMWA_USE_IMMERSIVE_DARK_MODE (20)
        let _ = DwmSetWindowAttribute(hwnd, 20, (&dark as *const u32).cast(), 4);
        // DWMWA_WINDOW_CORNER_PREFERENCE (33)
        let _ = DwmSetWindowAttribute(hwnd, 33, (&corner as *const u32).cast(), 4);
        // DWMWA_BORDER_COLOR (34)
        let _ = DwmSetWindowAttribute(hwnd, 34, (&border as *const u32).cast(), 4);
        // DWMWA_CAPTION_COLOR (35)
        let _ = DwmSetWindowAttribute(hwnd, 35, (&cap_bg as *const u32).cast(), 4);
        // DWMWA_TEXT_COLOR (36)
        let _ = DwmSetWindowAttribute(hwnd, 36, (&cap_txt as *const u32).cast(), 4);
    }
}

#[cfg(not(windows))]
pub fn apply_win32_titlebar_theme(
    _frame: &eframe::Frame,
    _caption_bg: Color32,
    _caption_text: Color32,
    _border_col: Color32,
    _is_dark: bool,
) {
}

/// Detect the user's Windows UI locale list (e.g. `["tr-TR", "en-US"]`).
pub fn get_system_locales() -> Vec<String> {
    let mut locales = Vec::new();
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
            fn LCIDToLocaleName(locale: u32, lp_name: *mut u16, cch_name: i32, dw_flags: u32)
                -> i32;
            fn GetUserDefaultLocaleName(lp_name: *mut u16, cch_name: i32) -> i32;
        }

        let mut buf = [0u16; 85];
        let ui_lang = unsafe { GetUserDefaultUILanguage() };
        let ui_len = unsafe {
            LCIDToLocaleName(u32::from(ui_lang), buf.as_mut_ptr(), buf.len() as i32, 0)
        };
        if ui_len > 1 {
            let tag = String::from_utf16_lossy(&buf[..(ui_len as usize - 1)]);
            if !tag.is_empty() {
                locales.push(tag);
            }
        }

        let mut reg_buf = [0u16; 85];
        let reg_len =
            unsafe { GetUserDefaultLocaleName(reg_buf.as_mut_ptr(), reg_buf.len() as i32) };
        if reg_len > 1 {
            let tag = String::from_utf16_lossy(&reg_buf[..(reg_len as usize - 1)]);
            if !tag.is_empty() && !locales.iter().any(|l| l.eq_ignore_ascii_case(&tag)) {
                locales.push(tag);
            }
        }
    }
    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let clean = val
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .split('@')
                    .next()
                    .unwrap_or("")
                    .replace('_', "-");
                if !clean.is_empty() && !clean.eq_ignore_ascii_case("C") {
                    locales.push(clean);
                }
            }
        }
    }
    locales
}

pub fn open_folder_in_explorer(path: &Path) {
    #[cfg(windows)]
    {
        let target = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        let _ = std::process::Command::new("explorer.exe").arg(target).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

/// Load real Windows system fonts (`Segoe UI`, `Consolas`, symbols + CJK/Arabic/Hebrew/Hindi/Thai)
/// so Turkish (`ğ ü ş ı İ ö ç`) and all 31 UI languages render with crisp native typography.
pub fn install_native_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    #[cfg(windows)]
    {
        let win_fonts = std::env::var("WINDIR")
            .map(|w| std::path::PathBuf::from(w).join("Fonts"))
            .unwrap_or_else(|_| std::path::PathBuf::from(r"C:\Windows\Fonts"));

        let prop_candidates: &[(&str, &str)] = &[
            ("segoe_ui", "segoeui.ttf"),
            ("arial", "arial.ttf"),
            ("tahoma", "tahoma.ttf"),
            ("segoe_sym", "seguisym.ttf"),
            ("nirmala", "Nirmala.ttf"),
            ("leelawadee", "LeelawUI.ttf"),
            ("meiryo", "meiryo.ttc"),
            ("malgun", "malgun.ttf"),
            ("msyh", "msyh.ttc"),
        ];

        let mut inserted_prop = Vec::new();
        for &(name, file) in prop_candidates {
            let p = win_fonts.join(file);
            if let Ok(bytes) = std::fs::read(&p) {
                fonts
                    .font_data
                    .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
                inserted_prop.push(name.to_owned());
            }
        }

        if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
            for (idx, name) in inserted_prop.iter().enumerate() {
                family.insert(idx, name.clone());
            }
        }

        let mono_candidates: &[(&str, &str)] = &[
            ("cascadia", "CascadiaMono.ttf"),
            ("consolas", "consola.ttf"),
        ];
        let mut inserted_mono = Vec::new();
        for &(name, file) in mono_candidates {
            let p = win_fonts.join(file);
            if let Ok(bytes) = std::fs::read(&p) {
                fonts
                    .font_data
                    .insert(name.to_owned(), Arc::new(FontData::from_owned(bytes)));
                inserted_mono.push(name.to_owned());
            }
        }
        if let Some(family) = fonts.families.get_mut(&FontFamily::Monospace) {
            for (idx, name) in inserted_mono.iter().enumerate() {
                family.insert(idx, name.clone());
            }
            for name in &inserted_prop {
                family.push(name.clone());
            }
        }
    }

    ctx.set_fonts(fonts);
}

#[cfg(windows)]
pub fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let report = format!("RustRAR panic: {info}\n\nBacktrace:\n{bt}\n");
        if let Some(local_app) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from) {
            let log_dir = local_app.join("RustRAR");
            let _ = std::fs::create_dir_all(&log_dir);
            let _ = std::fs::write(log_dir.join("crash.log"), &report);
        }
    }));
}
