<div align="center">

# Rust Wallpaper Engine

**An ultra-low-RAM, native Windows live wallpaper engine built in Rust.**

[![Release](https://img.shields.io/github/v/release/elrazaq/wallpaper-engine-rust?style=flat-square&color=e000d6)](https://github.com/elrazaq/wallpaper-engine-rust/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-00e6f5?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(24H2%2B)-8a2be2?style=flat-square)](#)
[![Built with Rust](https://img.shields.io/badge/Built%20with-Rust-orange?style=flat-square&logo=rust)](https://www.rust-lang.org/)

<br/>

![Rust Wallpaper Engine Preview](docs/preview.jpg)

</div>

---

## Overview

**Rust Wallpaper Engine** renders animated GIFs, hardware-decoded videos, and live modular desktop widgets directly behind your Windows desktop icons—without Electron, WebView, or heavy GPU framework overhead.

Designed specifically for **Windows 10 and Windows 11 (24H2+)**, it attaches cleanly to the `Progman` / `WorkerW` composition layer using a lightweight **Win32 GDI + D3D11 DXGI Flip-Model SwapChain** pipeline.

---

## Key Features

### Performance & Architecture
- **Low Memory Footprint**: Streaming frame-by-frame GIF decoding (`gif`) keeps only the active canvas in RAM instead of pre-loading hundreds of uncompressed RGBA frames.
- **Native Video Playback**: Hardware-accelerated video decoding via **Windows Media Foundation** (`IMFSourceReader`) with zero external FFmpeg DLLs.
- **Auto-Pause on Fullscreen**: Automatically pauses rendering when a fullscreen game or application is active.
- **Sleep/Wake & Explorer Recovery**: Automatically re-attaches to the desktop and resets the D3D11 swapchain after Windows sleep/wake or display changes.

### Cyberpunk Modular Widgets
| Widget | Description |
| :--- | :--- |
| **NIGHT TRAIN & LAKE** | 16-bit animated pixel-art GIF panels (25 FPS 2-way trains, water ripples, falling leaves). Supports `.gif`, `.mp4`, `.png`, `.jpg`, `.webp`. |
| **AUDIO** | Real-time **WASAPI Loopback** FFT spectrum visualizer paired with **Windows SMTC** track title, artist, playback status, and cyberpunk-stylized album art. |
| **CALENDAR** | Stacked digital clock, day/month/year readout, time-aware 16-bit Sun/Moon icon, and mini-month calendar grid. |
| **LOG** | Live Win32 process telemetry (`CreateToolhelp32Snapshot`) styled as a terminal task log. |
| **EYES** | Floating animated panel—drag its titlebar (or `Alt + Drag`) directly on the desktop without interfering with desktop icon clicks. |
| **NUMBERS, WORLD CLOCK & COUNTDOWN** | Randomized matrix display, multi-timezone clocks (`chrono-tz`), and configurable event countdowns. |

---

## Installation

### Option 1: Prebuilt Binary (Recommended)
1. Download the latest `wallpaper-engine-rust-v*-windows-x64.zip` from [Releases](https://github.com/elrazaq/wallpaper-engine-rust/releases).
2. Extract the archive and run `wallpaper-engine-rust.exe`.
3. Right-click the **System Tray** icon to pause/resume, toggle **Auto-Start on Boot**, reload `theme.toml`, or exit.

### Option 2: Build from Source
```powershell
git clone https://github.com/elrazaq/wallpaper-engine-rust.git
cd wallpaper-engine-rust
cargo build --release
.\target\release\wallpaper-engine-rust.exe
```

---

## Customization

All layout positions, colors, and media sources are configured via TOML without recompiling:

- **`config.toml`**: Global settings (`active_theme`, `monitor_mode`: `PerMonitor` / `Clone` / `Span`, `auto_pause_fullscreen`, `auto_start`, `target_fps`).
- **`assets/themes/cyberpunk/theme.toml`**: Theme palette (`background_color`, `accent_color`, `text_color`, `muted_color`) and per-widget normalized coordinates (`x`, `y`, `w`, `h`), `z_index`, and media paths.

After editing `theme.toml` or replacing `.gif`/`.mp4` files in `assets/themes/cyberpunk/media/`, right-click the tray icon and select **Reload Theme (theme.toml)**.

> **Tip:** To reposition the **EYES** window directly on the desktop, drag its titlebar (or hold `Alt` + drag). The new coordinates are saved automatically to `theme.toml`.

---

## Project Structure

```text
├── assets/
│   ├── app.ico
│   └── themes/cyberpunk/
│       ├── theme.toml
│       └── media/            # city_left.gif, city_right.gif, eyes.gif
├── docs/
│   └── preview.jpg
├── src/
│   ├── main.rs               # Win32 event loop, sleep/wake recovery, EYES drag
│   ├── config/schema.rs      # TOML configuration & theme schema
│   ├── media/                # Streaming GIF, Media Foundation video, WASAPI FFT, SMTC
│   ├── renderer/             # Double-buffered GDI + D3D11 DXGI Flip-Model SwapChain
│   ├── telemetry/            # Win32 process log
│   ├── ui/tray.rs            # System tray menu
│   └── win32/                # Progman/WorkerW attachment, multi-monitor, autostart, fullscreen
├── config.toml
└── LICENSE
```

---

## License

Licensed under the [MIT License](LICENSE).
