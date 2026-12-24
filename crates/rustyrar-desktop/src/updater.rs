use std::path::PathBuf;
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const REPO_API_LATEST: &str = "https://api.github.com/repos/velkchor/RustRAR/releases/latest";
const REPO_RELEASES_URL: &str = "https://github.com/velkchor/RustRAR/releases";
const ALLOWED_DOWNLOAD_PREFIX: &str = "https://github.com/velkchor/RustRAR/";

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub installer_url: Option<String>,
    pub installer_name: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn current_windows_arch_token() -> &'static str {
    match std::env::consts::ARCH {
        "x86_64" => "windows-x64-setup.exe",
        "x86" => "windows-x86-setup.exe",
        "aarch64" => "windows-arm64-setup.exe",
        _ => "windows-x64-setup.exe",
    }
}

fn parse_release_json(raw: &str) -> Result<UpdateInfo, String> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}');
    let json: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("invalid release metadata: {e}"))?;

    let tag = json["tag_name"]
        .as_str()
        .ok_or_else(|| "release tag missing".to_owned())?;
    let latest_version = tag.trim_start_matches(['v', 'V']).to_owned();
    let release_url = json["html_url"]
        .as_str()
        .filter(|u| u.starts_with(ALLOWED_DOWNLOAD_PREFIX))
        .unwrap_or(REPO_RELEASES_URL)
        .to_owned();

    let preferred = current_windows_arch_token();
    let mut installer_url = None;
    let mut installer_name = None;

    if cfg!(windows) {
        if let Some(assets) = json["assets"].as_array() {
            for a in assets {
                if let (Some(name), Some(url)) = (a["name"].as_str(), a["browser_download_url"].as_str()) {
                    let lower = name.to_ascii_lowercase();
                    if lower.contains(preferred) && url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
                        installer_url = Some(url.to_owned());
                        installer_name = Some(name.to_owned());
                        break;
                    }
                }
            }
        }
    }

    let current = current_version().to_owned();
    let update_available = is_newer(&latest_version, &current);

    Ok(UpdateInfo {
        current_version: current,
        latest_version,
        update_available,
        release_url,
        installer_url,
        installer_name,
    })
}

#[cfg(windows)]
pub fn check_for_update() -> Result<UpdateInfo, String> {
    let ps_script = format!(
        "[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); \
         $ProgressPreference='SilentlyContinue'; \
         $r=Invoke-WebRequest -Uri '{REPO_API_LATEST}' -Headers @{{'User-Agent'='RustRAR';'Accept'='application/vnd.github+json'}} -UseBasicParsing -TimeoutSec 12; \
         [Console]::Out.Write($r.Content)"
    );

    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to launch update check: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("update check failed: {}", stderr.trim()));
    }

    parse_release_json(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(windows))]
pub fn check_for_update() -> Result<UpdateInfo, String> {
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "12",
            "-H",
            "User-Agent: RustRAR",
            "-H",
            "Accept: application/vnd.github+json",
            REPO_API_LATEST,
        ])
        .output()
        .map_err(|e| format!("failed to run curl for update check: {e}"))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("update check failed: {}", stderr.trim()));
    }

    parse_release_json(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(windows)]
pub fn download_and_launch_installer(
    installer_url: &str,
    installer_name: &str,
) -> Result<(), String> {
    if !installer_url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return Err("refusing to download update from untrusted URL".to_owned());
    }
    let safe_name = PathBuf::from(installer_name)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| n.to_ascii_lowercase().ends_with(".exe"))
        .ok_or_else(|| "invalid installer filename".to_owned())?;

    let temp_path = std::env::temp_dir().join(&safe_name);
    let temp_str = temp_path.to_string_lossy().replace('\'', "''");
    let url_esc = installer_url.replace('\'', "''");

    let dl_script = format!(
        "$ProgressPreference='SilentlyContinue'; \
         Invoke-WebRequest -Uri '{url_esc}' -OutFile '{temp_str}' -UseBasicParsing -TimeoutSec 180"
    );
    let dl = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &dl_script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("failed to download update: {e}"))?;

    if !dl.status.success() || !temp_path.exists() {
        let stderr = String::from_utf8_lossy(&dl.stderr);
        return Err(format!("update download failed: {}", stderr.trim()));
    }

    let relaunch_exe = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
        .replace('\'', "''");

    let helper = format!(
        "Start-Sleep -Milliseconds 900; \
         $p = Start-Process -FilePath '{temp_str}' -ArgumentList '/S' -Wait -PassThru; \
         Remove-Item -LiteralPath '{temp_str}' -Force -ErrorAction SilentlyContinue; \
         if ($p.ExitCode -eq 0 -and (Test-Path -LiteralPath '{relaunch_exe}')) {{ Start-Process -FilePath '{relaunch_exe}' }}"
    );
    Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &helper])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("failed to start updater: {e}"))?;

    Ok(())
}

#[cfg(not(windows))]
pub fn download_and_launch_installer(_url: &str, _name: &str) -> Result<(), String> {
    Err("in-place installer update is Windows only; open the release page to download your Linux package".to_owned())
}

pub fn open_release_url(url: &str) {
    let safe_url = if url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        url
    } else {
        REPO_RELEASES_URL
    };
    #[cfg(windows)]
    {
        let _ = Command::new("explorer.exe").arg(safe_url).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(safe_url).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_works() {
        assert!(is_newer("0.4.1", "0.4.0"));
        assert!(is_newer("v1.0.0", "0.9.9"));
        assert!(!is_newer("0.4.0", "0.4.0"));
        assert!(!is_newer("0.3.9", "0.4.0"));
    }

    #[test]
    fn parses_github_release_and_rejects_untrusted_url() {
        let sample = r#"{
            "tag_name": "v9.9.9",
            "html_url": "https://evil.example/fake",
            "assets": [
                {
                    "name": "RustRAR-windows-x64-setup.exe",
                    "browser_download_url": "https://github.com/velkchor/RustRAR/releases/download/v9.9.9/RustRAR-windows-x64-setup.exe",
                    "size": 4123456
                }
            ]
        }"#;
        let info = parse_release_json(sample).unwrap();
        assert_eq!(info.latest_version, "9.9.9");
        assert!(info.update_available);
        assert_eq!(info.release_url, REPO_RELEASES_URL);
        if cfg!(all(windows, target_arch = "x86_64")) {
            assert_eq!(info.installer_name.as_deref(), Some("RustRAR-windows-x64-setup.exe"));
        }
    }
}
