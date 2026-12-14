# Rust Wallpaper Engine

A lightweight, low-RAM Windows live wallpaper engine written in Rust, featuring modular cyberpunk desktop widgets, streaming GIF/video playback, real-time WASAPI audio spectrum visualization, and Windows SMTC media integration.

## Features

- **Low-RAM Native Architecture**: Double-buffered Win32 GDI + D3D11 DXGI Flip-Model SwapChain (~66 MB private RAM), streaming frame-by-frame GIF decoder, and native Windows Media Foundation video playback.
- **Windows 11 24H2+ & Multi-Monitor Support**: Attaches behind desktop icons (`SHELLDLL_DefView`) via `Progman` / `WorkerW` with `PerMonitor`, `Clone`, and `Span` modes.
- **Cyberpunk Modular Theme**:
  - **NIGHT TRAIN & LAKE**: 16-bit animated pixel-art GIF panels (customizable via `theme.toml`).
  - **AUDIO**: Live WASAPI Loopback FFT spectrum visualizer + Windows SMTC track title, artist, playback status, and cyberpunk-stylized album thumbnail.
  - **CALENDAR, WORLD CLOCK & COUNTDOWN**: Scaled retro digital clock, mini-month calendar, timezones, and event countdowns.
  - **LOG & NUMBERS**: Live Win32 process telemetry log and randomized matrix panel.
  - **EYES**: Draggable floating pixel-art panel (drag the `EYES` titlebar or `Alt + Drag` without conflicting with desktop icons).
- **Power & Convenience**: Auto-start on Windows boot (`HKCU\...\Run`), automatic re-attach after sleep/wake (`WM_POWERBROADCAST`), auto-pause on fullscreen apps, and System Tray controls.

## Quick Start

```powershell
cargo build --release
.\target\release\wallpaper-engine-rust.exe
```

Customize layout, colors, and media paths in `config.toml` and `assets/themes/cyberpunk/theme.toml`, then right-click the tray icon and select **Reload Theme (theme.toml)**.
