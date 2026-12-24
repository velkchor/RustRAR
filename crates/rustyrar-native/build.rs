fn main() {
    #[cfg(windows)]
    {
        let out_dir = std::env::var("OUT_DIR").unwrap();
        let rc_path = format!("{out_dir}/icon.rc");
        let res_path = format!("{out_dir}/icon.res");
        let ico = std::path::Path::new("../../desktop/src-tauri/icons/icon.ico");
        if ico.exists() {
            let ico_abs = std::fs::canonicalize(ico).unwrap_or_else(|_| ico.to_path_buf());
            let ico_str = ico_abs.to_string_lossy().replace('\\', "/").trim_start_matches("//?/").to_owned();
            std::fs::write(&rc_path, format!("1 ICON \"{ico_str}\"\n")).ok();
            let status = std::process::Command::new("windres")
                .args([&rc_path, "-O", "coff", "-o", &res_path])
                .status();
            if matches!(status, Ok(s) if s.success()) {
                println!("cargo:rustc-link-arg={res_path}");
            }
        }
    }
}
