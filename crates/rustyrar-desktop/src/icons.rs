//! Real Windows shell icons (folder, per-extension and per-executable) cached as GPU textures.

use egui::{ColorImage, Context, TextureHandle, TextureOptions};
use std::collections::HashMap;
use std::path::Path;

type Raw = (Vec<u8>, usize, usize);

#[derive(Default)]
pub struct IconCache {
    map: HashMap<String, Option<TextureHandle>>,
}

impl IconCache {
    fn get_or(
        &mut self,
        ctx: &Context,
        key: String,
        load: impl FnOnce() -> Option<Raw>,
    ) -> Option<TextureHandle> {
        if let Some(hit) = self.map.get(&key) {
            return hit.clone();
        }
        let tex = load().map(|(rgba, w, h)| {
            ctx.load_texture(
                format!("icon-{key}"),
                ColorImage::from_rgba_unmultiplied([w, h], &rgba),
                TextureOptions::LINEAR,
            )
        });
        self.map.insert(key, tex.clone());
        tex
    }

    pub fn dir(&mut self, ctx: &Context) -> Option<TextureHandle> {
        self.get_or(ctx, "<dir>".to_owned(), || load_by_attributes("folder", true))
    }

    /// Icon registered in Windows for this file name's extension.
    pub fn by_name(&mut self, ctx: &Context, name: &str) -> Option<TextureHandle> {
        let ext = Path::new(name)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy().to_ascii_lowercase()))
            .unwrap_or_default();
        let probe = format!("file{ext}");
        self.get_or(ctx, ext, || load_by_attributes(&probe, false))
    }

    /// Embedded icon of the real file (applications, shortcuts, icons).
    pub fn real(&mut self, ctx: &Context, path: &Path) -> Option<TextureHandle> {
        let key = path.to_string_lossy().into_owned();
        self.get_or(ctx, key, || load_real(path))
    }
}

/// Extensions whose icon differs per file and must be read from the file itself.
pub fn has_own_icon(name: &str) -> bool {
    matches!(
        Path::new(name)
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .as_deref(),
        Some("exe" | "lnk" | "ico" | "msi" | "scr" | "url" | "cur")
    )
}

#[cfg(windows)]
fn load_by_attributes(name: &str, dir: bool) -> Option<Raw> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL,
    };
    use windows_sys::Win32::UI::Shell::SHGFI_USEFILEATTRIBUTES;
    let attrs = if dir {
        FILE_ATTRIBUTE_DIRECTORY
    } else {
        FILE_ATTRIBUTE_NORMAL
    };
    shell_icon(name, attrs, SHGFI_USEFILEATTRIBUTES)
}

#[cfg(windows)]
fn load_real(path: &Path) -> Option<Raw> {
    shell_icon(&path.to_string_lossy(), 0, 0)
        .or_else(|| load_by_attributes(&path.to_string_lossy(), false))
}

#[cfg(windows)]
fn shell_icon(name: &str, attrs: u32, extra_flags: u32) -> Option<Raw> {
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGetFileInfoW};
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut info: SHFILEINFOW = std::mem::zeroed();
        let ok = SHGetFileInfoW(
            wide.as_ptr(),
            attrs,
            &mut info,
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON | extra_flags,
        );
        if ok == 0 || info.hIcon.is_null() {
            return None;
        }
        let raw = hicon_to_rgba(info.hIcon);
        DestroyIcon(info.hIcon);
        raw
    }
}

#[cfg(windows)]
unsafe fn hicon_to_rgba(
    hicon: windows_sys::Win32::UI::WindowsAndMessaging::HICON,
) -> Option<Raw> {
    use core::ffi::c_void;
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
        GetDIBits, GetObjectW, ReleaseDC,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    unsafe {
        let mut ii: ICONINFO = std::mem::zeroed();
        if GetIconInfo(hicon, &mut ii) == 0 {
            return None;
        }

        let result = (|| {
            if ii.hbmColor.is_null() {
                return None;
            }
            let mut bm: BITMAP = std::mem::zeroed();
            GetObjectW(
                ii.hbmColor,
                std::mem::size_of::<BITMAP>() as i32,
                (&mut bm as *mut BITMAP).cast::<c_void>(),
            );
            let (w, h) = (bm.bmWidth, bm.bmHeight);
            if w <= 0 || h <= 0 {
                return None;
            }

            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };

            let len = (w * h * 4) as usize;
            let mut color = vec![0u8; len];
            let mut mask = vec![0u8; len];
            let hdc = GetDC(std::ptr::null_mut());
            let got_color = GetDIBits(
                hdc,
                ii.hbmColor,
                0,
                h as u32,
                color.as_mut_ptr().cast(),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let got_mask = !ii.hbmMask.is_null()
                && GetDIBits(
                    hdc,
                    ii.hbmMask,
                    0,
                    h as u32,
                    mask.as_mut_ptr().cast(),
                    &mut bmi,
                    DIB_RGB_COLORS,
                ) > 0;
            ReleaseDC(std::ptr::null_mut(), hdc);
            if got_color == 0 {
                return None;
            }

            let has_alpha = color.chunks_exact(4).any(|px| px[3] != 0);
            let mut rgba = Vec::with_capacity(len);
            for (i, px) in color.chunks_exact(4).enumerate() {
                let a = if has_alpha {
                    px[3]
                } else if got_mask && mask[i * 4] != 0 {
                    0
                } else {
                    255
                };
                rgba.extend_from_slice(&[px[2], px[1], px[0], a]);
            }
            Some((rgba, w as usize, h as usize))
        })();

        if !ii.hbmColor.is_null() {
            DeleteObject(ii.hbmColor);
        }
        if !ii.hbmMask.is_null() {
            DeleteObject(ii.hbmMask);
        }
        result
    }
}

#[cfg(not(windows))]
fn load_by_attributes(_name: &str, _dir: bool) -> Option<Raw> {
    None
}

#[cfg(not(windows))]
fn load_real(_path: &Path) -> Option<Raw> {
    None
}
