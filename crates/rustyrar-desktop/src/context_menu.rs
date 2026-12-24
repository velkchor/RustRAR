use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuStatus {
    pub supported: bool,
    pub enabled: bool,
    pub executable: Option<String>,
    pub win11_classic_menu: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuLabels {
    pub open: String,
    pub smart_extract: String,
    pub extract_here: String,
    pub extract_folder: String,
    pub compress: String,
}

impl Default for ContextMenuLabels {
    fn default() -> Self {
        Self {
            open: "Open with RustRAR".to_owned(),
            smart_extract: "Smart Extract (RustRAR)".to_owned(),
            extract_here: "Extract Here (RustRAR)".to_owned(),
            extract_folder: "Extract to Folder (RustRAR)".to_owned(),
            compress: "Compress with RustRAR".to_owned(),
        }
    }
}

#[cfg(windows)]
const WIN11_CLASSIC_CLSID: &str =
    r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}\InprocServer32";

#[cfg(windows)]
pub fn status() -> ContextMenuStatus {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let enabled = hkcu
        .open_subkey(r"Software\Classes\*\shell\RustRAR.Compress")
        .is_ok();
    let win11_classic_menu = hkcu.open_subkey(WIN11_CLASSIC_CLSID).is_ok();
    let executable = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned());

    ContextMenuStatus {
        supported: true,
        enabled,
        executable,
        win11_classic_menu,
    }
}

#[cfg(windows)]
pub fn set_win11_classic_menu(enable: bool) -> Result<ContextMenuStatus, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enable {
        let (k, _) = hkcu
            .create_subkey(WIN11_CLASSIC_CLSID)
            .map_err(|e| format!("registry write error: {e}"))?;
        k.set_value("", &"").map_err(|e| e.to_string())?;
    } else {
        let _ = hkcu.delete_subkey_all(
            r"Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}",
        );
    }
    Ok(status())
}

#[cfg(windows)]
pub fn set_enabled(
    enable: bool,
    labels: Option<ContextMenuLabels>,
) -> Result<ContextMenuStatus, String> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let exts = [
        ".zip", ".rar", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst",
        ".tzst", ".iso", ".001",
    ];

    if !enable {
        let _ = hkcu.delete_subkey_all(r"Software\Classes\*\shell\RustRAR.Compress");
        let _ = hkcu.delete_subkey_all(r"Software\Classes\Directory\shell\RustRAR.Compress");
        let _ = hkcu.delete_subkey_all(r"Software\Classes\*\shell\RustyRAR.Compress");
        let _ = hkcu.delete_subkey_all(r"Software\Classes\Directory\shell\RustyRAR.Compress");
        let _ = hkcu.delete_subkey_all(r"Software\Classes\Applications\rustyrar-desktop.exe");
        for ext in exts {
            for verb in [
                "RustRAR.Open",
                "RustRAR.SmartExtract",
                "RustRAR.ExtractHere",
                "RustRAR.ExtractFolder",
                "RustyRAR.Open",
                "RustyRAR.SmartExtract",
                "RustyRAR.ExtractHere",
                "RustyRAR.ExtractFolder",
                "RustyRAR.Menu",
            ] {
                let _ = hkcu.delete_subkey_all(format!(
                    r"Software\Classes\SystemFileAssociations\{ext}\shell\{verb}"
                ));
            }
        }
        return Ok(status());
    }

    let lbl = labels.unwrap_or_default();
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("unable to resolve current executable: {e}"))?;
    let exe_str = exe_path.to_string_lossy().into_owned();
    let icon_val = format!("{exe_str},0");

    let (compress_file, _) = hkcu
        .create_subkey(r"Software\Classes\*\shell\RustRAR.Compress")
        .map_err(|e| format!("registry write error: {e}"))?;
    compress_file
        .set_value("", &lbl.compress)
        .map_err(|e| e.to_string())?;
    compress_file
        .set_value("Icon", &icon_val)
        .map_err(|e| e.to_string())?;
    let (compress_file_cmd, _) = hkcu
        .create_subkey(r"Software\Classes\*\shell\RustRAR.Compress\command")
        .map_err(|e| e.to_string())?;
    compress_file_cmd
        .set_value("", &format!("\"{exe_str}\" create \"%1.zip\" \"%1\""))
        .map_err(|e| e.to_string())?;

    let (compress_dir, _) = hkcu
        .create_subkey(r"Software\Classes\Directory\shell\RustRAR.Compress")
        .map_err(|e| e.to_string())?;
    compress_dir
        .set_value("", &lbl.compress)
        .map_err(|e| e.to_string())?;
    compress_dir
        .set_value("Icon", &icon_val)
        .map_err(|e| e.to_string())?;
    let (compress_dir_cmd, _) = hkcu
        .create_subkey(r"Software\Classes\Directory\shell\RustRAR.Compress\command")
        .map_err(|e| e.to_string())?;
    compress_dir_cmd
        .set_value("", &format!("\"{exe_str}\" create \"%1.zip\" \"%1\""))
        .map_err(|e| e.to_string())?;

    // Register in Windows "Open with..." menu for supported archive extensions
    let (app_key, _) = hkcu
        .create_subkey(r"Software\Classes\Applications\rustyrar-desktop.exe")
        .map_err(|e| e.to_string())?;
    app_key
        .set_value("FriendlyAppName", &"RustRAR")
        .map_err(|e| e.to_string())?;
    let (app_icon, _) = hkcu
        .create_subkey(r"Software\Classes\Applications\rustyrar-desktop.exe\DefaultIcon")
        .map_err(|e| e.to_string())?;
    app_icon.set_value("", &icon_val).map_err(|e| e.to_string())?;
    let (app_cmd, _) = hkcu
        .create_subkey(r"Software\Classes\Applications\rustyrar-desktop.exe\shell\open\command")
        .map_err(|e| e.to_string())?;
    app_cmd
        .set_value("", &format!("\"{exe_str}\" \"%1\""))
        .map_err(|e| e.to_string())?;
    let (supported, _) = hkcu
        .create_subkey(r"Software\Classes\Applications\rustyrar-desktop.exe\SupportedTypes")
        .map_err(|e| e.to_string())?;
    for ext in exts {
        supported.set_value(ext, &"").map_err(|e| e.to_string())?;
    }

    for ext in exts {
        let verbs = [
            ("RustRAR.Open", lbl.open.as_str(), format!("\"{exe_str}\" \"%1\"")),
            (
                "RustRAR.SmartExtract",
                lbl.smart_extract.as_str(),
                format!("\"{exe_str}\" extract --smart \"%1\""),
            ),
            (
                "RustRAR.ExtractHere",
                lbl.extract_here.as_str(),
                format!("\"{exe_str}\" extract --here \"%1\""),
            ),
            (
                "RustRAR.ExtractFolder",
                lbl.extract_folder.as_str(),
                format!("\"{exe_str}\" extract --to-folder \"%1\""),
            ),
        ];

        for (verb_id, title, cmd) in verbs {
            let base = format!(r"Software\Classes\SystemFileAssociations\{ext}\shell\{verb_id}");
            let (k, _) = hkcu.create_subkey(&base).map_err(|e| e.to_string())?;
            k.set_value("", &title).map_err(|e| e.to_string())?;
            k.set_value("Icon", &icon_val).map_err(|e| e.to_string())?;
            let (k_cmd, _) = hkcu
                .create_subkey(format!(r"{base}\command"))
                .map_err(|e| e.to_string())?;
            k_cmd.set_value("", &cmd).map_err(|e| e.to_string())?;
        }
    }

    Ok(status())
}

#[cfg(not(windows))]
pub fn status() -> ContextMenuStatus {
    ContextMenuStatus {
        supported: false,
        enabled: false,
        executable: None,
        win11_classic_menu: false,
    }
}

#[cfg(not(windows))]
pub fn set_enabled(
    _enable: bool,
    _labels: Option<ContextMenuLabels>,
) -> Result<ContextMenuStatus, String> {
    Err("Windows Explorer context menu integration is available only on Windows.".to_owned())
}

#[cfg(not(windows))]
pub fn set_win11_classic_menu(_enable: bool) -> Result<ContextMenuStatus, String> {
    Err("Windows 11 context menu toggle is available only on Windows.".to_owned())
}
