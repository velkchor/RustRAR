param(
    [Parameter(Mandatory = $false)]
    [string]$ExecutablePath = "",
    [Parameter(Mandatory = $false)]
    [switch]$RegisterAssociations
)

$ErrorActionPreference = "Stop"

if ([string]::IsNullOrWhiteSpace($ExecutablePath)) {
    $candidates = @(
        (Join-Path $PSScriptRoot "..\target\release\rustyrar-desktop.exe"),
        (Join-Path $PSScriptRoot "..\target\debug\rustyrar-desktop.exe"),
        (Join-Path $PSScriptRoot "..\target\release\rustyrar.exe"),
        (Join-Path $PSScriptRoot "..\target\debug\rustyrar.exe")
    )
    foreach ($c in $candidates) {
        if (Test-Path -LiteralPath $c) {
            $ExecutablePath = (Resolve-Path -LiteralPath $c).Path
            break
        }
    }
}

if ([string]::IsNullOrWhiteSpace($ExecutablePath) -or -not (Test-Path -LiteralPath $ExecutablePath)) {
    throw "RustRAR executable not found. Build the project first or pass -ExecutablePath."
}

$uiName = [System.Globalization.CultureInfo]::CurrentUICulture.Name.ToLowerInvariant()
$lang = [System.Globalization.CultureInfo]::CurrentUICulture.TwoLetterISOLanguageName.ToLowerInvariant()
if ($uiName -like "zh-tw*" -or $uiName -like "zh-hk*" -or $uiName -like "zh-hant*") { $lang = "zh-tw" }
elseif ($lang -eq "zh") { $lang = "zh-cn" }
elseif ($lang -eq "nb" -or $lang -eq "nn") { $lang = "no" }

$labels = switch ($lang) {
    "tr"    { @{ Open = "RustRAR ile Aç"; Smart = "Akıllı Çıkar (RustRAR)"; Here = "Buraya Çıkar (RustRAR)"; Folder = "Klasöre Çıkar (RustRAR)"; Compress = "RustRAR ile Sıkıştır" } }
    "az"    { @{ Open = "RustRAR ilə aç"; Smart = "Ağıllı Çıxar (RustRAR)"; Here = "Buraya çıxar (RustRAR)"; Folder = "Qovluğa çıxar (RustRAR)"; Compress = "RustRAR ilə sıx" } }
    "de"    { @{ Open = "Mit RustRAR öffnen"; Smart = "Intelligent entpacken (RustRAR)"; Here = "Hier entpacken (RustRAR)"; Folder = "In Ordner entpacken (RustRAR)"; Compress = "Mit RustRAR komprimieren" } }
    "fr"    { @{ Open = "Ouvrir avec RustRAR"; Smart = "Extraction intelligente (RustRAR)"; Here = "Extraire ici (RustRAR)"; Folder = "Extraire dans un dossier (RustRAR)"; Compress = "Compresser avec RustRAR" } }
    "es"    { @{ Open = "Abrir con RustRAR"; Smart = "Extracción inteligente (RustRAR)"; Here = "Extraer aquí (RustRAR)"; Folder = "Extraer en carpeta (RustRAR)"; Compress = "Comprimir con RustRAR" } }
    "it"    { @{ Open = "Apri con RustRAR"; Smart = "Estrazione intelligente (RustRAR)"; Here = "Estrai qui (RustRAR)"; Folder = "Estrai in cartella (RustRAR)"; Compress = "Comprimi con RustRAR" } }
    "pt"    { @{ Open = "Abrir com RustRAR"; Smart = "Extração inteligente (RustRAR)"; Here = "Extrair aqui (RustRAR)"; Folder = "Extrair para pasta (RustRAR)"; Compress = "Compactar com RustRAR" } }
    "ru"    { @{ Open = "Открыть в RustRAR"; Smart = "Умное извлечение (RustRAR)"; Here = "Извлечь сюда (RustRAR)"; Folder = "Извлечь в папку (RustRAR)"; Compress = "Сжать с помощью RustRAR" } }
    "uk"    { @{ Open = "Відкрити у RustRAR"; Smart = "Розумне розпакування (RustRAR)"; Here = "Розпакувати сюди (RustRAR)"; Folder = "Розпакувати в теку (RustRAR)"; Compress = "Стиснути за допомогою RustRAR" } }
    "pl"    { @{ Open = "Otwórz w RustRAR"; Smart = "Inteligentne wypakowanie (RustRAR)"; Here = "Wypakuj tutaj (RustRAR)"; Folder = "Wypakuj do folderu (RustRAR)"; Compress = "Skompresuj za pomocą RustRAR" } }
    "nl"    { @{ Open = "Openen met RustRAR"; Smart = "Slim uitpakken (RustRAR)"; Here = "Hier uitpakken (RustRAR)"; Folder = "Uitpakken naar map (RustRAR)"; Compress = "Comprimeren met RustRAR" } }
    "sv"    { @{ Open = "Öppna med RustRAR"; Smart = "Smart extrahering (RustRAR)"; Here = "Extrahera här (RustRAR)"; Folder = "Extrahera till mapp (RustRAR)"; Compress = "Komprimera med RustRAR" } }
    "no"    { @{ Open = "Åpne med RustRAR"; Smart = "Smart utpakking (RustRAR)"; Here = "Pakk ut her (RustRAR)"; Folder = "Pakk ut til mappe (RustRAR)"; Compress = "Komprimer med RustRAR" } }
    "da"    { @{ Open = "Åbn med RustRAR"; Smart = "Smart udpakning (RustRAR)"; Here = "Udpak her (RustRAR)"; Folder = "Udpak til mappe (RustRAR)"; Compress = "Komprimér med RustRAR" } }
    "fi"    { @{ Open = "Avaa RustRARilla"; Smart = "Älykäs purku (RustRAR)"; Here = "Pura tähän (RustRAR)"; Folder = "Pura kansioon (RustRAR)"; Compress = "Pakkaa RustRARilla" } }
    "cs"    { @{ Open = "Otevřít v RustRAR"; Smart = "Chytré rozbalení (RustRAR)"; Here = "Rozbalit zde (RustRAR)"; Folder = "Rozbalit do složky (RustRAR)"; Compress = "Komprimovat pomocí RustRAR" } }
    "hu"    { @{ Open = "Megnyitás ezzel: RustRAR"; Smart = "Okos kibontás (RustRAR)"; Here = "Kibontás ide (RustRAR)"; Folder = "Kibontás mappába (RustRAR)"; Compress = "Tömörítés RustRAR-ral" } }
    "ro"    { @{ Open = "Deschide cu RustRAR"; Smart = "Extragere inteligentă (RustRAR)"; Here = "Extrage aici (RustRAR)"; Folder = "Extrage în dosar (RustRAR)"; Compress = "Comprimă cu RustRAR" } }
    "el"    { @{ Open = "Άνοιγμα με RustRAR"; Smart = "Έξυπνη εξαγωγή (RustRAR)"; Here = "Εξαγωγή εδώ (RustRAR)"; Folder = "Εξαγωγή σε φάκελο (RustRAR)"; Compress = "Συμπίεση με RustRAR" } }
    "ar"    { @{ Open = "فتح باستخدام RustRAR"; Smart = "استخراج ذكي (RustRAR)"; Here = "استخراج هنا (RustRAR)"; Folder = "استخراج إلى مجلد (RustRAR)"; Compress = "ضغط باستخدام RustRAR" } }
    "fa"    { @{ Open = "باز کردن با RustRAR"; Smart = "استخراج هوشمند (RustRAR)"; Here = "استخراج در اینجا (RustRAR)"; Folder = "استخراج در پوشه (RustRAR)"; Compress = "فشرده‌سازی با RustRAR" } }
    "he"    { @{ Open = "פתח באמצעות RustRAR"; Smart = "חילוץ חכם (RustRAR)"; Here = "חלץ לכאן (RustRAR)"; Folder = "חלץ לתיקייה (RustRAR)"; Compress = "דחוס עם RustRAR" } }
    "hi"    { @{ Open = "RustRAR से खोलें"; Smart = "स्मार्ट एक्सट्रैक्ट (RustRAR)"; Here = "यहाँ निकालें (RustRAR)"; Folder = "फ़ोल्डर में निकालें (RustRAR)"; Compress = "RustRAR से संपीड़ित करें" } }
    "id"    { @{ Open = "Buka dengan RustRAR"; Smart = "Ekstrak Cerdas (RustRAR)"; Here = "Ekstrak di Sini (RustRAR)"; Folder = "Ekstrak ke Folder (RustRAR)"; Compress = "Kompres dengan RustRAR" } }
    "vi"    { @{ Open = "Mở bằng RustRAR"; Smart = "Giải nén thông minh (RustRAR)"; Here = "Giải nén tại đây (RustRAR)"; Folder = "Giải nén vào thư mục (RustRAR)"; Compress = "Nén bằng RustRAR" } }
    "th"    { @{ Open = "เปิดด้วย RustRAR"; Smart = "แตกไฟล์อัจฉริยะ (RustRAR)"; Here = "แตกไฟล์ที่นี่ (RustRAR)"; Folder = "แตกไฟล์ไปยังโฟลเดอร์ (RustRAR)"; Compress = "บีบอัดด้วย RustRAR" } }
    "ja"    { @{ Open = "RustRAR で開く"; Smart = "スマート展開 (RustRAR)"; Here = "ここに展開 (RustRAR)"; Folder = "フォルダに展開 (RustRAR)"; Compress = "RustRAR で圧縮" } }
    "ko"    { @{ Open = "RustRAR로 열기"; Smart = "스마트 압축 풀기 (RustRAR)"; Here = "여기에 풀기 (RustRAR)"; Folder = "폴더에 풀기 (RustRAR)"; Compress = "RustRAR로 압축" } }
    "zh-cn" { @{ Open = "使用 RustRAR 打开"; Smart = "智能解压 (RustRAR)"; Here = "解压到当前文件夹 (RustRAR)"; Folder = "解压到单独文件夹 (RustRAR)"; Compress = "使用 RustRAR 压缩" } }
    "zh-tw" { @{ Open = "以 RustRAR 開啟"; Smart = "智慧解壓縮 (RustRAR)"; Here = "解壓縮至此 (RustRAR)"; Folder = "解壓縮至資料夾 (RustRAR)"; Compress = "以 RustRAR 壓縮" } }
    default { @{ Open = "Open with RustRAR"; Smart = "Smart Extract (RustRAR)"; Here = "Extract Here (RustRAR)"; Folder = "Extract to Folder (RustRAR)"; Compress = "Compress with RustRAR" } }
}

$hkcu = [Microsoft.Win32.Registry]::CurrentUser
$icon = "$ExecutablePath,0"
$exeDir = Split-Path -Parent $ExecutablePath
$exeName = Split-Path -Leaf $ExecutablePath
$openCmd = "`"$ExecutablePath`" `"%1`""
$exts = @(".rar", ".zip", ".7z", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst", ".tzst", ".iso", ".001")

function Set-ShellCommand([string]$subKey, [string]$label, [string]$cmd) {
    $key = $hkcu.CreateSubKey($subKey, $true)
    $key.SetValue("", $label)
    $key.SetValue("Icon", $icon)
    $key.Dispose()

    $cmdKey = $hkcu.CreateSubKey("$subKey\command", $true)
    $cmdKey.SetValue("", $cmd)
    $cmdKey.Dispose()
}

# Context menu verbs
Set-ShellCommand "Software\Classes\*\shell\RustRAR.Compress" $labels.Compress "`"$ExecutablePath`" create `"%1.zip`" `"%1`""
Set-ShellCommand "Software\Classes\Directory\shell\RustRAR.Compress" $labels.Compress "`"$ExecutablePath`" create `"%1.zip`" `"%1`""

# App Paths registration
$appPathKey = $hkcu.CreateSubKey("Software\Microsoft\Windows\CurrentVersion\App Paths\$exeName", $true)
$appPathKey.SetValue("", $ExecutablePath)
$appPathKey.SetValue("Path", $exeDir)
$appPathKey.Dispose()

# Windows "Open with..." and "Default Apps" registration
$appBase = "Software\Classes\Applications\$exeName"
$appKey = $hkcu.CreateSubKey($appBase, $true)
$appKey.SetValue("FriendlyAppName", "RustRAR")
$appKey.Dispose()
$appIcon = $hkcu.CreateSubKey("$appBase\DefaultIcon", $true)
$appIcon.SetValue("", $icon)
$appIcon.Dispose()
$appOpen = $hkcu.CreateSubKey("$appBase\shell\open", $true)
$appOpen.SetValue("FriendlyAppName", "RustRAR")
$appOpen.Dispose()
$appCmd = $hkcu.CreateSubKey("$appBase\shell\open\command", $true)
$appCmd.SetValue("", $openCmd)
$appCmd.Dispose()
Set-ShellCommand "$appBase\shell\RustRAR.SmartExtract" $labels.Smart "`"$ExecutablePath`" extract --smart `"%1`""
Set-ShellCommand "$appBase\shell\RustRAR.ExtractHere" $labels.Here "`"$ExecutablePath`" extract --here `"%1`""
Set-ShellCommand "$appBase\shell\RustRAR.ExtractFolder" $labels.Folder "`"$ExecutablePath`" extract --to-folder `"%1`""

$supKey = $hkcu.CreateSubKey("$appBase\SupportedTypes", $true)

# Register Capabilities + RegisteredApplications so Windows Default Apps allows choosing RustRAR for .rar, .zip, .7z...
$capKey = $hkcu.CreateSubKey("Software\RustRAR\Capabilities", $true)
$capKey.SetValue("ApplicationName", "RustRAR")
$capKey.SetValue("ApplicationDescription", "Modern, memory-safe archive manager for RAR, ZIP, 7Z, TAR, GZ, BZ2, XZ, ZST, and ISO")
$capKey.Dispose()
$capFa = $hkcu.CreateSubKey("Software\RustRAR\Capabilities\FileAssociations", $true)
$regApps = $hkcu.CreateSubKey("Software\RegisteredApplications", $true)
$regApps.SetValue("RustRAR", "Software\RustRAR\Capabilities")
$regApps.Dispose()

foreach ($ext in $exts) {
    $supKey.SetValue($ext, "")
    $clean = $ext.TrimStart(".")
    $progId = "RustRAR.Archive.$clean"
    $upper = $clean.ToUpperInvariant()
    $friendly = if ($upper -eq "001") { "RustRAR Split Archive" } elseif ($upper -eq "ISO") { "RustRAR ISO Disc Image" } else { "RustRAR $upper Archive" }

    # ProgID + DefaultIcon + Application metadata + shell\open\command
    $pidKey = $hkcu.CreateSubKey("Software\Classes\$progId", $true)
    $pidKey.SetValue("", $friendly)
    $pidKey.SetValue("FriendlyTypeName", $friendly)
    $pidKey.Dispose()
    $pidApp = $hkcu.CreateSubKey("Software\Classes\$progId\Application", $true)
    $pidApp.SetValue("ApplicationName", "RustRAR")
    $pidApp.SetValue("ApplicationDescription", "Modern, memory-safe archive manager for RAR, ZIP, 7Z, TAR, GZ, BZ2, XZ, ZST, and ISO")
    $pidApp.SetValue("ApplicationIcon", $icon)
    $pidApp.Dispose()
    $pidIcon = $hkcu.CreateSubKey("Software\Classes\$progId\DefaultIcon", $true)
    $pidIcon.SetValue("", $icon)
    $pidIcon.Dispose()
    $pidCmd = $hkcu.CreateSubKey("Software\Classes\$progId\shell\open\command", $true)
    $pidCmd.SetValue("", $openCmd)
    $pidCmd.Dispose()

    # OpenWithProgids + OpenWithList + Capabilities FileAssociations
    $owp = $hkcu.CreateSubKey("Software\Classes\$ext\OpenWithProgids", $true)
    $owp.SetValue($progId, "")
    $owp.Dispose()
    $owl = $hkcu.CreateSubKey("Software\Classes\$ext\OpenWithList\$exeName", $true)
    $owl.Dispose()
    $capFa.SetValue($ext, $progId)

    if ($RegisterAssociations) {
        $extKey = $hkcu.CreateSubKey("Software\Classes\$ext", $true)
        $extKey.SetValue("", $progId)
        $extKey.Dispose()
    }

    # Right-click menu verbs on archive files
    Set-ShellCommand "Software\Classes\SystemFileAssociations\$ext\shell\RustRAR.Open" $labels.Open $openCmd
    Set-ShellCommand "Software\Classes\SystemFileAssociations\$ext\shell\RustRAR.SmartExtract" $labels.Smart "`"$ExecutablePath`" extract --smart `"%1`""
    Set-ShellCommand "Software\Classes\SystemFileAssociations\$ext\shell\RustRAR.ExtractHere" $labels.Here "`"$ExecutablePath`" extract --here `"%1`""
    Set-ShellCommand "Software\Classes\SystemFileAssociations\$ext\shell\RustRAR.ExtractFolder" $labels.Folder "`"$ExecutablePath`" extract --to-folder `"%1`""
}

$capFa.Dispose()
$supKey.Dispose()

# Notify Windows Explorer immediately
Add-Type -Namespace RustRARShell -Name Native -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("shell32.dll")]
public static extern void SHChangeNotify(int wEventId, uint uFlags, System.IntPtr dwItem1, System.IntPtr dwItem2);
'@ -ErrorAction SilentlyContinue
try { [RustRARShell.Native]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero) } catch {}

Write-Host "Registered localized RustRAR Explorer menus & Default App associations (HKCU, lang=$lang) using $ExecutablePath"
