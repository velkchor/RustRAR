use std::path::PathBuf;
#[cfg(windows)]
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
fn run_ps(script: &str) -> Option<String> {
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-STA", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if s.is_empty() { None } else { Some(s) }
}

#[cfg(windows)]
pub fn open_archive_dialog() -> Option<PathBuf> {
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$d = New-Object System.Windows.Forms.OpenFileDialog
$d.Title = 'Open Archive — RustyRAR'
$d.Filter = 'Supported Archives (*.zip;*.rar;*.7z;*.tar;*.gz;*.tgz;*.zst;*.tbz2)|*.zip;*.rar;*.7z;*.tar;*.gz;*.tgz;*.zst;*.tar.gz;*.tar.zst'
if ($d.ShowDialog() -eq 'OK') { [Console]::Out.Write($d.FileName) }
"#;
    run_ps(script).map(PathBuf::from)
}

#[cfg(windows)]
pub fn pick_files_dialog() -> Vec<PathBuf> {
    let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$d = New-Object System.Windows.Forms.OpenFileDialog
$d.Title = 'Select Files to Compress'
$d.Multiselect = $true
$d.Filter = 'All Files (*.*)|*.*'
if ($d.ShowDialog() -eq 'OK') { $d.FileNames -join "`n" | Write-Output }
"#;
    run_ps(script)
        .map(|s| s.lines().filter(|l| !l.trim().is_empty()).map(|l| PathBuf::from(l.trim())).collect())
        .unwrap_or_default()
}

#[cfg(windows)]
pub fn pick_folder_dialog(title: &str) -> Option<PathBuf> {
    let safe_title = title.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
         $d.Description = '{safe_title}'; \
         if ($d.ShowDialog() -eq 'OK') {{ [Console]::Out.Write($d.SelectedPath) }}"
    );
    run_ps(&script).map(PathBuf::from)
}

#[cfg(windows)]
pub fn save_archive_dialog(default_name: &str, ext: &str) -> Option<PathBuf> {
    let safe_name = default_name.replace('\'', "''");
    let safe_ext = ext.replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; \
         $d = New-Object System.Windows.Forms.SaveFileDialog; \
         $d.Title = 'Save Archive — RustyRAR'; \
         $d.FileName = '{safe_name}'; \
         $d.Filter = 'Archive (*.{safe_ext})|*.{safe_ext}|All Files (*.*)|*.*'; \
         if ($d.ShowDialog() -eq 'OK') {{ [Console]::Out.Write($d.FileName) }}"
    );
    run_ps(&script).map(PathBuf::from)
}

#[cfg(target_os = "linux")]
pub fn open_archive_dialog() -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Open Archive — RustyRAR")
        .add_filter("Archives", &["zip", "rar", "7z", "tar", "gz", "tgz", "zst"])
        .add_filter("All files", &["*"])
        .pick_file()
}

#[cfg(target_os = "linux")]
pub fn pick_files_dialog() -> Vec<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select Files to Compress")
        .pick_files()
        .unwrap_or_default()
}

#[cfg(target_os = "linux")]
pub fn pick_folder_dialog(title: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_title(title).pick_folder()
}

#[cfg(target_os = "linux")]
pub fn save_archive_dialog(default_name: &str, ext: &str) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title("Save Archive — RustyRAR")
        .set_file_name(default_name)
        .add_filter("Archive", &[ext])
        .save_file()
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn open_archive_dialog() -> Option<PathBuf> { None }
#[cfg(not(any(windows, target_os = "linux")))]
pub fn pick_files_dialog() -> Vec<PathBuf> { Vec::new() }
#[cfg(not(any(windows, target_os = "linux")))]
pub fn pick_folder_dialog(_title: &str) -> Option<PathBuf> { None }
#[cfg(not(any(windows, target_os = "linux")))]
pub fn save_archive_dialog(_default_name: &str, _ext: &str) -> Option<PathBuf> { None }
