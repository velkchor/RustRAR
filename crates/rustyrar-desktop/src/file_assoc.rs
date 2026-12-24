use serde::Serialize;

pub const ALL_ARCHIVE_EXTS: &[&str] = &[
    ".rar", ".zip", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst", ".tzst",
    ".iso", ".001",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileAssocStatus {
    pub supported: bool,
    pub registered_extensions: Vec<String>,
    pub all_extensions: Vec<String>,
}

#[cfg(windows)]
fn notify_shell_assoc_changed() {
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(
            w_event_id: i32,
            u_flags: u32,
            dw_item1: *const core::ffi::c_void,
            dw_item2: *const core::ffi::c_void,
        );
    }
    // SHCNE_ASSOCCHANGED = 0x08000000, SHCNF_IDLIST = 0x0000
    unsafe {
        SHChangeNotify(0x0800_0000, 0, core::ptr::null(), core::ptr::null());
    }
}

#[cfg(windows)]
fn prog_id_for_ext(ext: &str) -> String {
    let clean = ext.trim_start_matches('.');
    format!("RustRAR.Archive.{clean}")
}

#[cfg(windows)]
fn friendly_type_for_ext(ext: &str) -> String {
    let clean = ext.trim_start_matches('.').to_ascii_uppercase();
    if clean == "001" {
        "RustRAR Split Archive".to_owned()
    } else if clean == "ISO" {
        "RustRAR ISO Disc Image".to_owned()
    } else {
        format!("RustRAR {clean} Archive")
    }
}

#[cfg(windows)]
pub fn status() -> FileAssocStatus {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mut registered = Vec::new();
    for &ext in ALL_ARCHIVE_EXTS {
        let prog_id = prog_id_for_ext(ext);
        let has_progid = hkcu
            .open_subkey(format!(r"Software\Classes\{prog_id}"))
            .is_ok();
        let has_ext_binding = hkcu
            .open_subkey(format!(r"Software\Classes\{ext}\OpenWithProgids"))
            .ok()
            .and_then(|k| k.get_value::<String, _>(&prog_id).ok())
            .is_some();
        if has_progid && has_ext_binding {
            registered.push(ext.to_owned());
        }
    }

    FileAssocStatus {
        supported: true,
        registered_extensions: registered,
        all_extensions: ALL_ARCHIVE_EXTS.iter().map(|s| (*s).to_owned()).collect(),
    }
}

#[cfg(windows)]
pub fn set_associations(extensions: &[String]) -> Result<FileAssocStatus, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("unable to resolve current executable: {e}"))?;
    let exe_str = exe_path.to_string_lossy().into_owned();
    let exe_dir = exe_path
        .parent()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    let exe_name = exe_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "rustyrar-desktop.exe".to_owned());
    let icon_val = format!("{exe_str},0");
    let open_command = format!("\"{exe_str}\" \"%1\"");

    let wanted: std::collections::HashSet<String> = extensions
        .iter()
        .map(|s| {
            let low = s.trim().to_ascii_lowercase();
            if low.starts_with('.') {
                low
            } else {
                format!(".{low}")
            }
        })
        .collect();

    if !wanted.is_empty() {
        // 1. Register App Paths so Windows Shell & Default Apps resolve the executable cleanly
        let (app_paths, _) = hkcu
            .create_subkey(format!(
                r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe_name}"
            ))
            .map_err(|e| e.to_string())?;
        app_paths.set_value("", &exe_str).map_err(|e| e.to_string())?;
        if !exe_dir.is_empty() {
            let _ = app_paths.set_value("Path", &exe_dir);
        }

        // 2. Register Applications\<exe> so Windows "Open with" & "Default Apps" always list RustRAR
        let app_reg_base = format!(r"Software\Classes\Applications\{exe_name}");
        let (app_key, _) = hkcu.create_subkey(&app_reg_base).map_err(|e| e.to_string())?;
        app_key
            .set_value("FriendlyAppName", &"RustRAR")
            .map_err(|e| e.to_string())?;
        let (app_icon, _) = hkcu
            .create_subkey(format!(r"{app_reg_base}\DefaultIcon"))
            .map_err(|e| e.to_string())?;
        app_icon
            .set_value("", &icon_val)
            .map_err(|e| e.to_string())?;
        let (app_open, _) = hkcu
            .create_subkey(format!(r"{app_reg_base}\shell\open"))
            .map_err(|e| e.to_string())?;
        app_open
            .set_value("FriendlyAppName", &"RustRAR")
            .map_err(|e| e.to_string())?;
        let (app_cmd, _) = hkcu
            .create_subkey(format!(r"{app_reg_base}\shell\open\command"))
            .map_err(|e| e.to_string())?;
        app_cmd
            .set_value("", &open_command)
            .map_err(|e| e.to_string())?;

        // 3. Register Capabilities + RegisteredApplications for Windows 10/11 Default Apps UI
        let (cap_key, _) = hkcu
            .create_subkey(r"Software\RustRAR\Capabilities")
            .map_err(|e| e.to_string())?;
        cap_key
            .set_value("ApplicationName", &"RustRAR")
            .map_err(|e| e.to_string())?;
        cap_key
            .set_value(
                "ApplicationDescription",
                &"Modern, memory-safe archive manager for RAR, ZIP, 7Z, TAR, GZ, BZ2, XZ, ZST, and ISO",
            )
            .map_err(|e| e.to_string())?;
        let (reg_apps, _) = hkcu
            .create_subkey(r"Software\RegisteredApplications")
            .map_err(|e| e.to_string())?;
        reg_apps
            .set_value("RustRAR", &r"Software\RustRAR\Capabilities")
            .map_err(|e| e.to_string())?;
    } else {
        if let Ok(reg_apps) = hkcu.open_subkey_with_flags(
            r"Software\RegisteredApplications",
            winreg::enums::KEY_SET_VALUE,
        ) {
            let _ = reg_apps.delete_value("RustRAR");
        }
        let _ = hkcu.delete_subkey_all(r"Software\RustRAR\Capabilities");
    }

    let sup_types_path = format!(r"Software\Classes\Applications\{exe_name}\SupportedTypes");

    for &ext in ALL_ARCHIVE_EXTS {
        let prog_id = prog_id_for_ext(ext);
        if wanted.contains(ext) {
            let friendly = friendly_type_for_ext(ext);

            // ProgID definition with Application metadata + DefaultIcon + open command
            let (pid_key, _) = hkcu
                .create_subkey(format!(r"Software\Classes\{prog_id}"))
                .map_err(|e| e.to_string())?;
            pid_key.set_value("", &friendly).map_err(|e| e.to_string())?;
            let _ = pid_key.set_value("FriendlyTypeName", &friendly);

            let (pid_app, _) = hkcu
                .create_subkey(format!(r"Software\Classes\{prog_id}\Application"))
                .map_err(|e| e.to_string())?;
            let _ = pid_app.set_value("ApplicationName", &"RustRAR");
            let _ = pid_app.set_value(
                "ApplicationDescription",
                &"Modern, memory-safe archive manager for RAR, ZIP, 7Z, TAR, GZ, BZ2, XZ, ZST, and ISO",
            );
            let _ = pid_app.set_value("ApplicationIcon", &icon_val);

            let (icon_key, _) = hkcu
                .create_subkey(format!(r"Software\Classes\{prog_id}\DefaultIcon"))
                .map_err(|e| e.to_string())?;
            icon_key.set_value("", &icon_val).map_err(|e| e.to_string())?;

            let (open_cmd, _) = hkcu
                .create_subkey(format!(r"Software\Classes\{prog_id}\shell\open\command"))
                .map_err(|e| e.to_string())?;
            open_cmd
                .set_value("", &open_command)
                .map_err(|e| e.to_string())?;

            // Bind extension to ProgID + OpenWithProgids + OpenWithList + SupportedTypes + Capabilities
            let (ext_key, _) = hkcu
                .create_subkey(format!(r"Software\Classes\{ext}"))
                .map_err(|e| e.to_string())?;
            let _ = ext_key.set_value("", &prog_id);

            let (owp, _) = hkcu
                .create_subkey(format!(r"Software\Classes\{ext}\OpenWithProgids"))
                .map_err(|e| e.to_string())?;
            owp.set_value(&prog_id, &"").map_err(|e| e.to_string())?;

            let _ = hkcu.create_subkey(format!(r"Software\Classes\{ext}\OpenWithList\{exe_name}"));

            let (sup_key, _) = hkcu.create_subkey(&sup_types_path).map_err(|e| e.to_string())?;
            let _ = sup_key.set_value(ext, &"");

            let (cap_fa, _) = hkcu
                .create_subkey(r"Software\RustRAR\Capabilities\FileAssociations")
                .map_err(|e| e.to_string())?;
            cap_fa.set_value(ext, &prog_id).map_err(|e| e.to_string())?;
        } else {
            let _ = hkcu.delete_subkey_all(format!(r"Software\Classes\{prog_id}"));
            if let Ok(owp) = hkcu.open_subkey_with_flags(
                format!(r"Software\Classes\{ext}\OpenWithProgids"),
                winreg::enums::KEY_SET_VALUE,
            ) {
                let _ = owp.delete_value(&prog_id);
            }
            let _ = hkcu.delete_subkey_all(format!(
                r"Software\Classes\{ext}\OpenWithList\{exe_name}"
            ));
            if let Ok(ext_key) = hkcu.open_subkey_with_flags(
                format!(r"Software\Classes\{ext}"),
                winreg::enums::KEY_READ | winreg::enums::KEY_SET_VALUE,
            ) {
                if ext_key
                    .get_value::<String, _>("")
                    .ok()
                    .as_deref()
                    == Some(prog_id.as_str())
                {
                    let _ = ext_key.delete_value("");
                }
            }
            if let Ok(cap_fa) = hkcu.open_subkey_with_flags(
                r"Software\RustRAR\Capabilities\FileAssociations",
                winreg::enums::KEY_SET_VALUE,
            ) {
                let _ = cap_fa.delete_value(ext);
            }
        }
    }

    notify_shell_assoc_changed();
    Ok(status())
}

#[cfg(windows)]
pub fn open_default_apps_settings() -> Result<(), String> {
    // Deep-link directly to RustRAR inside Windows 10/11 Default Apps (falls back to Default Apps home)
    let deep = std::process::Command::new("explorer.exe")
        .arg("ms-settings:defaultapps?registeredAppUser=RustRAR")
        .spawn();
    if deep.is_ok() {
        return Ok(());
    }
    std::process::Command::new("explorer.exe")
        .arg("ms-settings:defaultapps")
        .spawn()
        .map_err(|e| format!("failed to open Windows Default Apps settings: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn status() -> FileAssocStatus {
    FileAssocStatus {
        supported: false,
        registered_extensions: Vec::new(),
        all_extensions: ALL_ARCHIVE_EXTS.iter().map(|s| (*s).to_owned()).collect(),
    }
}

#[cfg(not(windows))]
pub fn set_associations(_extensions: &[String]) -> Result<FileAssocStatus, String> {
    Err("File association registration is available only on Windows.".to_owned())
}

#[cfg(not(windows))]
pub fn open_default_apps_settings() -> Result<(), String> {
    Err("Not supported on this OS.".to_owned())
}
