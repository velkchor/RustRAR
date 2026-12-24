<p align="center"><img src=".github/assets/logo.png" width="128" alt="RustRAR logo"></p>

<h1 align="center">RustRAR</h1>

<p align="center"><b>Fast, offline, native Rust GPU archive manager for Windows and Linux.</b><br>
Built with pure Rust (<code>eframe</code> / <code>egui</code> + OpenGL) — zero WebView2, zero Electron, zero telemetry.</p>

<p align="center">
  <a href="https://github.com/velkchor/RustRAR/releases/latest"><img src="https://img.shields.io/github/v/release/velkchor/RustRAR?label=version&color=f97316" alt="Latest release"></a>
  <a href="https://github.com/velkchor/RustRAR/releases"><img src="https://img.shields.io/github/downloads/velkchor/RustRAR/total?label=downloads&color=f97316" alt="Total downloads"></a>
  <a href="https://github.com/velkchor/RustRAR/stargazers"><img src="https://img.shields.io/github/stars/velkchor/RustRAR?style=flat&label=stars&color=f97316" alt="GitHub stars"></a>
  <img src="https://img.shields.io/badge/Windows-x64%20%7C%20x86%20%7C%20arm64-f97316" alt="Windows x64, x86, arm64">
  <img src="https://img.shields.io/badge/Linux-x86__64%20%7C%20aarch64-f97316" alt="Linux x86_64, aarch64">
  <img src="https://img.shields.io/badge/license-MIT-f97316" alt="MIT license">
</p>

---

## Download (`v0.4.1`)

### Windows

| Architecture | Installer (NSIS, no admin) | Portable Bundle |
| --- | --- | --- |
| **x64** | [RustRAR-windows-x64-setup.exe](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-windows-x64-setup.exe) | [RustRAR-windows-x64-portable.zip](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-windows-x64-portable.zip) |
| **x86 (32-bit)** | [RustRAR-windows-x86-setup.exe](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-windows-x86-setup.exe) | [RustRAR-windows-x86-portable.zip](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-windows-x86-portable.zip) |
| **ARM64** | [RustRAR-windows-arm64-setup.exe](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-windows-arm64-setup.exe) | [RustRAR-windows-arm64-portable.zip](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-windows-arm64-portable.zip) |

### Linux

| Package | `x86_64` | `aarch64` (ARM64) |
| --- | --- | --- |
| **Flatpak** | [RustRAR-linux-x86_64.flatpak](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-x86_64.flatpak) | [RustRAR-linux-aarch64.flatpak](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-aarch64.flatpak) |
| **AppImage** | [RustRAR-linux-x86_64.AppImage](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-x86_64.AppImage) | [RustRAR-linux-aarch64.AppImage](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-aarch64.AppImage) |
| **Debian / Ubuntu (`.deb`)** | [RustRAR-linux-x86_64.deb](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-x86_64.deb) | [RustRAR-linux-aarch64.deb](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-aarch64.deb) |
| **Fedora / RHEL (`.rpm`)** | [RustRAR-linux-x86_64.rpm](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-x86_64.rpm) | [RustRAR-linux-aarch64.rpm](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-aarch64.rpm) |
| **Archive (`.tar.gz`)** | [RustRAR-linux-x86_64.tar.gz](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-x86_64.tar.gz) | [RustRAR-linux-aarch64.tar.gz](https://github.com/velkchor/RustRAR/releases/latest/download/RustRAR-linux-aarch64.tar.gz) |

```sh
# Install Flatpak bundle locally
flatpak install --user RustRAR-linux-x86_64.flatpak
flatpak run io.github.velkchor.RustRAR
```

[All releases](https://github.com/velkchor/RustRAR/releases)

---

## Features

- **100% native Rust GPU desktop app.** Hardware-accelerated `eframe` / `egui` (`glow` OpenGL) UI with a real Win32 titlebar dynamically tinted via `DwmSetWindowAttribute` (`Windows 10/11`), native right-click context menus, and zero browser runtime.
- **Real Windows shell icons.** Displays native folder icons, registered per-extension file icons, and real embedded icons for `.exe`, `.lnk`, `.ico`, `.msi`, `.scr`, `.url`, and `.cur` files.
- **11 themes (`Rust Forge` default).** Switch live between Rust Forge, Obsidian, Porcelain Light, Nord Frost, Tokyo Night, Catppuccin Mocha, Gruvbox, Dracula, Emerald, Solarized, and Rose Pine.
- **31 UI languages.** Automatically detects your OS display language on first launch or lets you pick manually in Settings (with native Windows font fallback for Turkish, Cyrillic, CJK, Arabic, Hebrew, Hindi, and Thai).
- **Ultra compression & real Solid 7z.** Choose **Auto** or **Custom** defaults with 5 quick profiles (`Auto`, `Fast`, `Balanced`, `Maximum`, `Ultra`), multi-threaded Zstd (up to level 22), LZMA2 (up to level 9), Deflate, Bzip2, XZ, and continuous **Solid 7z** blocks.
- **Split archives (`.001`).** Create multi-volume archives (`10 MB`, `25 MB`, `100 MB`, `700 MB`, `4 GB`, or custom MB), extract transparently, and join parts back into a single archive.
- **Smart Extract.** Extracts directly when an archive has a single top-level folder (avoiding `foo/foo/`) or wraps loose files inside a clean archive-named folder automatically.
- **In-archive editing & conversion.** Add files, delete entries, or rename entries inside `.zip`, `.7z`, `.tar`, `.tar.gz`, `.tar.bz2`, `.tar.xz`, and `.tar.zst` archives; convert archives between formats in one click.
- **Archive Diff, Benchmark & Comments.** Compare two archive versions side-by-side (`Added` / `Removed` / `Modified`), benchmark Deflate / Zstd / Bzip2 / LZMA2 speed & size in one table, and view/edit embedded archive comments.
- **Preview & Checksums.** Inspect text, source code, images (GPU texture), PDFs, and binary hex dumps without extracting. Copy **SHA-256**, **MD5**, **BLAKE3**, or **CRC32** checksums in one click.
- **Windows Explorer integration.** Per-user (HKCU, no admin required) right-click menu with optional Windows 11 direct top-level menu toggle, default app / `.rar` file associations, and compact standalone progress window.
- **Removable recent archives.** Remove individual entries (`×` or right-click) or clear all recent archives at once.
- **Zip-Slip protection.** Every extracted path is strictly sanitized against `..`, drive letters, UNC paths, NUL bytes, Windows reserved device names, and escaping symlinks.
- **GitHub Releases auto-update.** Checks `velkchor/RustRAR` releases asynchronously on startup (silent if offline), shows an update badge in the menu bar when a newer version exists, and installs the matching Windows architecture (`x64`/`x86`/`arm64`) update in-place from **Settings -> Updates**. Zero ads, zero telemetry, zero accounts.

## Supported Formats

| Format | Browse & Preview | Extract | Create | Edit In-Place | AES-256 |
| --- | :---: | :---: | :---: | :---: | :---: |
| `.zip` | Yes | Yes | Yes | Yes | Create & Extract |
| `.7z` | Yes | Yes | Yes (Solid) | Yes | Create & Extract |
| `.rar` | Yes | Yes | Extract-only* | - | Extract |
| `.tar` | Yes | Yes | Yes | Yes | - |
| `.tar.gz` / `.tgz` | Yes | Yes | Yes | Yes | - |
| `.tar.bz2` / `.tbz2` | Yes | Yes | Yes | Yes | - |
| `.tar.xz` / `.txz` | Yes | Yes | Yes | Yes | - |
| `.tar.zst` / `.tzst` | Yes | Yes | Yes | Yes | - |
| `.gz` | Yes | Yes | Yes | Single-file | - |
| `.bz2` | Yes | Yes | Yes | Single-file | - |
| `.xz` | Yes | Yes | Yes | Single-file | - |
| `.zst` | Yes | Yes | Yes | Single-file | - |
| `.iso` | Yes | Yes | Read-only | - | - |

<sub>*RAR creation uses a proprietary format; use `.7z` or `.zip` when creating archives.</sub>

## Desktop & CLI

Both binaries share the same `rustyrar-core` engine:

- **`rustyrar-desktop`** — Native GPU/Win32 archive explorer with preview pane, themes, 31 languages, and shell integration.
- **`rustyrar`** — Fast terminal CLI for scripts and automation.

```powershell
rustyrar.exe list bundle.zip
rustyrar.exe create backup.7z .\folder --level ultra --solid --password "secret"
rustyrar.exe create backup.zip .\folder --level maximum
rustyrar.exe extract bundle.7z --to-folder
rustyrar.exe extract bundle.rar --here
rustyrar.exe test bundle.zip
```

## Workspace Layout

```text
crates/rustyrar-core      Archive, encryption, diff, benchmark, hash & Zip-Slip security engine
crates/rustyrar-cli       Command-line tool (rustyrar)
crates/rustyrar-desktop   Native Rust GPU/Win32 desktop app (eframe / egui / glow)
packaging/linux/          Linux .desktop entry and application icon
packaging/flatpak/        Flatpak manifest (io.github.velkchor.RustRAR)
scripts/                  NSIS Windows installer & HKCU context-menu scripts
.github/workflows/        Multi-arch CI release workflow (Windows & Linux)
```

## Building from Source

### Windows

Requires Windows 10/11, Rust (stable), and optionally NSIS 3.x for packaging:

```powershell
cargo test --workspace
cargo build --release -p rustyrar-cli -p rustyrar-desktop
makensis scripts\installer.nsi
```

### Linux

Requires stable Rust, a C/C++ toolchain, `pkg-config`, and OpenGL/X11/Wayland dev headers (`libgl1-mesa-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libxcursor-dev`, `libxrandr-dev`, `libxi-dev`, `libgtk-3-dev`):

```sh
cargo test --workspace
cargo build --release -p rustyrar-cli -p rustyrar-desktop
```

## License

MIT — see [LICENSE](LICENSE).
