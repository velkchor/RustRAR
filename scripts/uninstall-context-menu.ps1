$ErrorActionPreference = "Stop"

$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$subKeys = @(
    "Software\Classes\*\shell\RustRAR.Compress",
    "Software\Classes\Directory\shell\RustRAR.Compress",
    "Software\Classes\*\shell\RustyRAR.Compress",
    "Software\Classes\Directory\shell\RustyRAR.Compress",
    "Software\Classes\Applications\rustyrar-desktop.exe",
    "Software\Microsoft\Windows\CurrentVersion\App Paths\rustyrar-desktop.exe",
    "Software\RustRAR\Capabilities"
)

$exts = @(".rar", ".zip", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst", ".tzst", ".iso", ".001")
foreach ($ext in $exts) {
    $clean = $ext.TrimStart(".")
    $subKeys += "Software\Classes\RustRAR.Archive.$clean"
    $subKeys += "Software\Classes\$ext\OpenWithList\rustyrar-desktop.exe"
    foreach ($verb in @(
        "RustRAR.Open", "RustRAR.SmartExtract", "RustRAR.ExtractHere", "RustRAR.ExtractFolder",
        "RustyRAR.Open", "RustyRAR.SmartExtract", "RustyRAR.ExtractHere", "RustyRAR.ExtractFolder"
    )) {
        $subKeys += "Software\Classes\SystemFileAssociations\$ext\shell\$verb"
    }
    try {
        $owp = $hkcu.OpenSubKey("Software\Classes\$ext\OpenWithProgids", $true)
        if ($owp) {
            $owp.DeleteValue("RustRAR.Archive.$clean", $false)
            $owp.Dispose()
        }
    } catch {}
}

try {
    $regApps = $hkcu.OpenSubKey("Software\RegisteredApplications", $true)
    if ($regApps) {
        $regApps.DeleteValue("RustRAR", $false)
        $regApps.Dispose()
    }
} catch {}

foreach ($k in $subKeys) {
    $hkcu.DeleteSubKeyTree($k, $false)
}

Write-Host "Removed RustRAR per-user Explorer context menu and file association entries from HKCU."
