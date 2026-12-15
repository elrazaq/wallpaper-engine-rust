use crate::config::{CountdownTarget, ThemeConfig, TimezoneEntry, WidgetKind};
use crate::media::audio_wasapi::AudioSpectrum;
use crate::media::gif_stream::StreamingGif;
use crate::media::smtc::{stylize_cyberpunk_rgba, MediaSessionInfo, SmtcMonitor};
use crate::media::video_mf::VideoPlayerMf;
use crate::telemetry::network_log::{LogEntry, NetworkTaskLog};
use chrono::{DateTime, Datelike, Local, NaiveDate, Timelike};
use chrono_tz::Tz;
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::core::{Interface, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC,
    DeleteObject, DrawTextW, FillRect, GetDC, ReleaseDC, SelectObject, SetBkMode,
    SetStretchBltMode, SetTextColor, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    COLORONCOLOR, DIB_RGB_COLORS, DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
    HBITMAP, HDC, HFONT, HGDIOBJ, SRCCOPY, TRANSPARENT,
};

pub struct BgraImage {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub enum MediaSource {
    Static(BgraImage),
    Gif {
        decoder: StreamingGif,
        bgra: Vec<u8>,
    },
    Video {
        player: VideoPlayerMf,
        bgra: Vec<u8>,
    },
    Failed,
}

pub struct SharedProviders {
    pub spectrum: AudioSpectrum,
    pub smtc: SmtcMonitor,
    pub net_log: NetworkTaskLog,
    pub numbers_grid: Vec<Vec<(String, bool)>>,
    pub last_numbers_tick: Instant,
    pub bars_buf: Vec<f32>,
    pub media_cache: HashMap<String, MediaSource>,
    pub smtc_thumb_bgra: Option<BgraImage>,
    pub smtc_thumb_rev: u64,
}

impl SharedProviders {
    pub fn new() -> Self {
        let mut s = Self {
            spectrum: AudioSpectrum::start(48),
            smtc: SmtcMonitor::start(),
            net_log: NetworkTaskLog::new(40, 1500),
            numbers_grid: Vec::new(),
            last_numbers_tick: Instant::now() - Duration::from_secs(10),
            bars_buf: vec![0.0; 48],
            media_cache: HashMap::new(),
            smtc_thumb_bgra: None,
            smtc_thumb_rev: 0,
        };
        s.refresh_numbers(3, 9, 0);
        s
    }

    pub fn clear_media_cache(&mut self) {
        self.media_cache.clear();
    }

    pub fn update(&mut self, now: Instant) {
        self.spectrum.get_bars(&mut self.bars_buf);
        self.net_log.poll();
        self.refresh_numbers(3, 9, 180);
        let _ = now;
    }

    fn refresh_numbers(&mut self, cols: usize, rows: usize, refresh_ms: u64) {
        let now = Instant::now();
        if !self.numbers_grid.is_empty()
            && now.duration_since(self.last_numbers_tick) < Duration::from_millis(refresh_ms.max(60))
        {
            return;
        }
        self.last_numbers_tick = now;
        let mut grid = Vec::with_capacity(rows);
        for _ in 0..rows {
            let mut row = Vec::with_capacity(cols);
            for _ in 0..cols {
                let num = fastrand::u32(10_000_000..99_999_999);
                let hi = fastrand::u8(0..10) == 0;
                row.push((format!("{}", num), hi));
            }
            grid.push(row);
        }
        self.numbers_grid = grid;
    }

    pub fn get_media_bgra(&mut self, path_str: &str, now: Instant) -> Option<(u32, u32, &[u8])> {
        if !self.media_cache.contains_key(path_str) {
            let loaded = load_media_source(path_str);
            self.media_cache.insert(path_str.to_string(), loaded);
        }

        match self.media_cache.get_mut(path_str)? {
            MediaSource::Static(img) => Some((img.width, img.height, &img.bgra)),
            MediaSource::Gif { decoder, bgra } => {
                let (w, h) = (decoder.width, decoder.height);
                if let Some(rgba) = decoder.poll_frame(now) {
                    rgba_to_bgra(rgba, bgra);
                }
                Some((w, h, bgra))
            }
            MediaSource::Video { player, bgra } => {
                let (w, h) = (player.width, player.height);
                if let Some(rgba) = player.poll_frame(now) {
                    rgba_to_bgra(rgba, bgra);
                }
                Some((w, h, bgra))
            }
            MediaSource::Failed => None,
        }
    }

    pub fn sync_smtc(&mut self, cyberpunk: bool) -> (MediaSessionInfo, Option<(u32, u32, &[u8])>) {
        let session = self.smtc.snapshot();
        if session.revision != self.smtc_thumb_rev {
            self.smtc_thumb_rev = session.revision;
            if let Some((w, h, mut rgba)) = session.thumbnail_rgba.clone() {
                if cyberpunk {
                    stylize_cyberpunk_rgba(w, h, &mut rgba);
                }
                let mut bgra = vec![0u8; rgba.len()];
                rgba_to_bgra(&rgba, &mut bgra);
                self.smtc_thumb_bgra = Some(BgraImage {
                    width: w,
                    height: h,
                    bgra,
                });
            } else {
                self.smtc_thumb_bgra = None;
            }
        }
        let thumb = self
            .smtc_thumb_bgra
            .as_ref()
            .map(|b| (b.width, b.height, b.bgra.as_slice()));
        (session, thumb)
    }
}

fn rgba_to_bgra(rgba: &[u8], bgra: &mut Vec<u8>) {
    bgra.resize(rgba.len(), 255);
    for (dst, src) in bgra.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        dst[0] = src[2];
        dst[1] = src[1];
        dst[2] = src[0];
        dst[3] = src[3];
    }
}

fn load_media_source(path_str: &str) -> MediaSource {
    let path = Path::new(path_str);
    if !path.exists() {
        return MediaSource::Failed;
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "gif" {
        if let Ok(mut decoder) = StreamingGif::open(path) {
            let mut bgra = Vec::new();
            if let Some(rgba) = decoder.poll_frame(Instant::now()) {
                rgba_to_bgra(rgba, &mut bgra);
            } else {
                rgba_to_bgra(decoder.current_rgba(), &mut bgra);
            }
            return MediaSource::Gif { decoder, bgra };
        }
    } else if matches!(ext.as_str(), "mp4" | "mov" | "wmv" | "mkv" | "avi") {
        if let Ok(player) = VideoPlayerMf::open(path, 30) {
            let len = (player.width * player.height * 4) as usize;
            return MediaSource::Video {
                player,
                bgra: vec![0; len],
            };
        }
    } else if let Ok(img) = image::open(path) {
        let rgba = img.to_rgba8();
        let mut bgra = Vec::new();
        rgba_to_bgra(rgba.as_raw(), &mut bgra);
        return MediaSource::Static(BgraImage {
            width: rgba.width(),
            height: rgba.height(),
            bgra,
        });
    }
    MediaSource::Failed
}

pub struct GdiBackbuffer {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    d3d_ctx: Option<ID3D11DeviceContext>,
    swap_chain: Option<IDXGISwapChain1>,
    pub width: i32,
    pub height: i32,
    font_sm: HFONT,
    font_md: HFONT,
    font_lg: HFONT,
    font_xl: HFONT,
    font_cal_clock: HFONT,
    font_cal_month: HFONT,
    font_cal_grid: HFONT,
}

impl GdiBackbuffer {
    pub fn new(hwnd: HWND, width: i32, height: i32) -> Self {
        unsafe {
            let w = width.max(1);
            let h = height.max(1);
            let screen_dc = GetDC(HWND::default());
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .expect("CreateDIBSection failed");
            let old_obj = SelectObject(mem_dc, bitmap);
            SetBkMode(mem_dc, TRANSPARENT);
            SetStretchBltMode(mem_dc, COLORONCOLOR);
            ReleaseDC(HWND::default(), screen_dc);

            let (d3d_ctx, swap_chain) = create_d3d11_swapchain(hwnd, w as u32, h as u32);

            Self {
                mem_dc,
                bitmap,
                old_obj,
                bits: bits as *mut u8,
                d3d_ctx,
                swap_chain,
                width: w,
                height: h,
                font_sm: create_mono_font(13, false),
                font_md: create_mono_font(16, true),
                font_lg: create_mono_font(22, true),
                font_xl: create_mono_font(28, true),
                font_cal_clock: create_mono_font((h / 18).clamp(32, 64), true),
                font_cal_month: create_mono_font((h / 28).clamp(22, 42), true),
                font_cal_grid: create_mono_font((h / 50).clamp(15, 24), false),
            }
        }
    }

    pub fn reset_swapchain(&mut self, hwnd: HWND) {
        self.swap_chain = None;
        self.d3d_ctx = None;
        unsafe {
            let (d3d_ctx, swap_chain) =
                create_d3d11_swapchain(hwnd, self.width as u32, self.height as u32);
            self.d3d_ctx = d3d_ctx;
            self.swap_chain = swap_chain;
        }
    }

    pub fn render_and_blit(
        &self,
        hwnd: HWND,
        theme: &ThemeConfig,
        providers: &mut SharedProviders,
        now: Instant,
    ) -> bool {
        let bg = rgb(theme.background_color);
        let accent = rgb(theme.accent_color);
        let dark_border = rgb([
            (theme.accent_color[0] as f32 * 0.35) as u8,
            (theme.accent_color[1] as f32 * 0.35) as u8,
            (theme.accent_color[2] as f32 * 0.35) as u8,
            255,
        ]);
        let text_col = rgb(theme.text_color);
        let muted = rgb(theme.muted_color);

        unsafe {
            self.fill_rect(0, 0, self.width, self.height, bg);

            let mut ordered: Vec<crate::config::WidgetConfig> = theme
                .widgets
                .iter()
                .filter(|w| w.visible)
                .cloned()
                .collect();
            ordered.sort_by_key(|w| w.z_index);

            for w in &ordered {
                let rx = (w.rect.x * self.width as f32).round() as i32;
                let ry = (w.rect.y * self.height as f32).round() as i32;
                let rw = ((w.rect.w * self.width as f32).round() as i32).max(32);
                let rh = ((w.rect.h * self.height as f32).round() as i32).max(32);

                let (cx, cy, cw, ch) = if w.show_frame {
                    let title_h = 22;
                    let bw = theme.border_width.round().max(1.0) as i32;
                    self.fill_rect(rx, ry, rw, rh, bg);
                    self.fill_rect(rx, ry, rw, title_h, accent);
                    self.draw_text(
                        rx + 8,
                        ry,
                        rw - 28,
                        title_h,
                        &w.title,
                        0x00FFFFFF,
                        self.font_sm,
                        false,
                    );
                    // [x] box
                    self.fill_rect(rx + rw - 18, ry + 4, 14, 14, 0x00FFFFFF);
                    self.draw_text(
                        rx + rw - 18,
                        ry + 3,
                        14,
                        14,
                        "x",
                        accent,
                        self.font_sm,
                        true,
                    );
                    self.stroke_rect(rx, ry, rw, rh, bw, accent);
                    // Subtle darker inner hairline border for depth
                    self.stroke_rect(
                        rx + bw,
                        ry + title_h,
                        rw - bw * 2,
                        rh - title_h - bw,
                        1,
                        dark_border,
                    );
                    (
                        rx + bw + 1,
                        ry + title_h + 1,
                        rw - bw * 2 - 2,
                        rh - title_h - bw - 2,
                    )
                } else {
                    self.fill_rect(rx, ry, rw, rh, bg);
                    (rx, ry, rw, rh)
                };

                match &w.kind {
                    WidgetKind::Visual { media_path, .. } => {
                        if let Some((mw, mh, data)) = providers.get_media_bgra(media_path, now) {
                            self.blit_bgra(cx, cy, cw, ch, mw as i32, mh as i32, data);
                        }
                    }
                    WidgetKind::Audio {
                        bar_count,
                        cyberpunk_thumbnail,
                        ..
                    } => {
                        let bars = providers.bars_buf.clone();
                        let slice_len = (*bar_count).min(bars.len());
                        let (session, thumb) = providers.sync_smtc(*cyberpunk_thumbnail);
                        self.draw_audio(
                            cx,
                            cy,
                            cw,
                            ch,
                            &session,
                            thumb,
                            &bars[..slice_len],
                            accent,
                            text_col,
                            muted,
                        );
                    }
                    WidgetKind::Calendar { show_mini_month } => {
                        self.draw_calendar(cx, cy, cw, ch, accent, text_col, muted, *show_mini_month);
                    }
                    WidgetKind::Log { .. } => {
                        self.draw_log(cx, cy, cw, ch, providers.net_log.entries(), accent, text_col, muted);
                    }
                    WidgetKind::Numbers { .. } => {
                        self.draw_numbers(cx, cy, cw, ch, &providers.numbers_grid, accent, text_col);
                    }
                    WidgetKind::WorldClock { zones } => {
                        self.draw_world_clock(cx, cy, cw, ch, zones, accent, text_col, muted);
                    }
                    WidgetKind::Countdown { targets } => {
                        self.draw_countdown(cx, cy, cw, ch, targets, accent, text_col, muted);
                    }
                    WidgetKind::Shader { shader_path } => {
                        self.draw_text(cx, cy, cw, ch, shader_path, accent, self.font_sm, true);
                    }
                }
            }

            if let (Some(ctx), Some(sc)) = (&self.d3d_ctx, &self.swap_chain) {
                if !self.bits.is_null() {
                    if let Ok(backbuffer) = sc.GetBuffer::<ID3D11Texture2D>(0) {
                        ctx.UpdateSubresource(
                            &backbuffer,
                            0,
                            None,
                            self.bits as *const _,
                            (self.width * 4) as u32,
                            0,
                        );
                    }
                    let hr = sc.Present(1, DXGI_PRESENT(0));
                    if hr.is_err() {
                        crate::win32::workerw::debug_log(&format!("Present failed: {:?}", hr));
                        return false;
                    }
                }
                true
            } else {
                let win_dc = GetDC(hwnd);
                let _ = BitBlt(win_dc, 0, 0, self.width, self.height, self.mem_dc, 0, 0, SRCCOPY);
                ReleaseDC(hwnd, win_dc);
                true
            }
        }
    }

    pub unsafe fn blit_to_dc(&self, dst_dc: HDC) {
        if self.swap_chain.is_none() {
            let _ = BitBlt(dst_dc, 0, 0, self.width, self.height, self.mem_dc, 0, 0, SRCCOPY);
        }
    }

    unsafe fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, colorref: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(colorref));
        let r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        FillRect(self.mem_dc, &r, brush);
        let _ = DeleteObject(brush);
    }

    unsafe fn stroke_rect(&self, x: i32, y: i32, w: i32, h: i32, bw: i32, colorref: u32) {
        self.fill_rect(x, y, w, bw, colorref);
        self.fill_rect(x, y + h - bw, w, bw, colorref);
        self.fill_rect(x, y, bw, h, colorref);
        self.fill_rect(x + w - bw, y, bw, h, colorref);
    }

    unsafe fn draw_text(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        text: &str,
        colorref: u32,
        font: HFONT,
        center: bool,
    ) {
        if w <= 2 || h <= 2 || text.is_empty() {
            return;
        }
        let old_f = SelectObject(self.mem_dc, font);
        SetTextColor(self.mem_dc, windows::Win32::Foundation::COLORREF(colorref));
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        let mut r = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        let fmt = if center {
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
        } else {
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
        };
        DrawTextW(self.mem_dc, &mut wide, &mut r, fmt);
        SelectObject(self.mem_dc, old_f);
    }

    unsafe fn blit_bgra(
        &self,
        dx: i32,
        dy: i32,
        dw: i32,
        dh: i32,
        sw: i32,
        sh: i32,
        bgra: &[u8],
    ) {
        if dw <= 0 || dh <= 0 || sw <= 0 || sh <= 0 || bgra.is_empty() {
            return;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: sw,
                biHeight: -sh,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        StretchDIBits(
            self.mem_dc,
            dx,
            dy,
            dw,
            dh,
            0,
            0,
            sw,
            sh,
            Some(bgra.as_ptr() as *const _),
            &bmi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_audio(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        session: &MediaSessionInfo,
        thumb: Option<(u32, u32, &[u8])>,
        bars: &[f32],
        accent: u32,
        text_col: u32,
        muted: u32,
    ) {
        let pad = (h / 16).clamp(10, 18);
        let ix = x + pad;
        let iy = y + pad;
        let iw = w - pad * 2;
        let ih = h - pad * 2;
        if iw < 40 || ih < 40 {
            return;
        }

        let title = if session.title.is_empty() {
            "No Active Media"
        } else {
            &session.title
        };
        let artist = if session.artist.is_empty() {
            "System Audio Loopback"
        } else {
            &session.artist
        };

        self.draw_text(ix, iy, iw, 26, title, text_col, self.font_lg, false);
        self.draw_text(ix, iy + 28, iw, 20, artist, muted, self.font_md, false);

        let top_area = 54;
        let bot_area = 24;
        let thumb_sz = (ih - top_area - bot_area).clamp(56, 165);
        let ty = iy + top_area;
        if let Some((tw, th, data)) = thumb {
            self.blit_bgra(ix, ty, thumb_sz, thumb_sz, tw as i32, th as i32, data);
        } else {
            self.fill_rect(ix, ty, thumb_sz, thumb_sz, 0x001C0814);
            self.draw_text(ix, ty, thumb_sz, thumb_sz, "♪", accent, self.font_xl, true);
        }
        self.stroke_rect(ix, ty, thumb_sz, thumb_sz, 1, accent);

        let sx = ix + thumb_sz + 14;
        let sw = iw - thumb_sz - 14;
        if sw > 16 && !bars.is_empty() {
            let step = sw as f32 / bars.len() as f32;
            let bar_w = (step * 0.72).max(2.0) as i32;
            for (i, &val) in bars.iter().enumerate() {
                let bh = ((val * thumb_sz as f32) as i32).max(3);
                let bx = sx + (i as f32 * step) as i32;
                self.fill_rect(bx, ty + thumb_sz - bh, bar_w, bh, accent);
            }
        }

        self.draw_text(ix, iy + ih - 18, iw, 18, &session.status, muted, self.font_sm, false);
    }

    unsafe fn draw_calendar(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        accent: u32,
        text_col: u32,
        muted: u32,
        show_mini_month: bool,
    ) {
        let now = Local::now();
        let pad_x = (w / 22).max(16);
        let pad_y = (h / 12).max(12);
        let ix = x + pad_x;
        let iy = y + pad_y;

        let line_h = ((h - pad_y * 2) / 3).clamp(34, 72);
        let clock_w = (w / 5).max(76);

        self.draw_text(ix, iy, clock_w, line_h, &format!("{:02}", now.hour()), accent, self.font_cal_clock, false);
        self.draw_text(ix, iy + line_h, clock_w, line_h, &format!("{:02}", now.minute()), text_col, self.font_cal_clock, false);
        self.draw_text(ix, iy + line_h * 2, clock_w, line_h, &format!("{:02}", now.second()), text_col, self.font_cal_clock, false);

        // Detailed 16-bit Sun (06:00-17:59) or Crescent Moon + Stars (18:00-05:59)
        let icon_cx = ix + clock_w + 18;
        let icon_cy = iy + line_h / 2;
        let is_day = (6..18).contains(&now.hour());
        if is_day {
            self.draw_16bit_sun(icon_cx, icon_cy, accent);
        } else {
            self.draw_16bit_moon(icon_cx, icon_cy, accent, text_col);
        }

        // Day number, Month name, and Year in center
        let mid_x = ix + clock_w + 48;
        let mid_w = (w / 3).max(130);
        self.draw_text(
            mid_x + mid_w / 3,
            iy + line_h / 2 - 4,
            mid_w / 2,
            line_h,
            &format!("{:02}", now.day()),
            accent,
            self.font_cal_month,
            false,
        );
        self.draw_text(
            mid_x,
            iy + line_h + line_h / 2 - 4,
            mid_w,
            line_h,
            &now.format("%B").to_string(),
            text_col,
            self.font_cal_month,
            false,
        );
        self.draw_text(
            mid_x + mid_w / 4,
            iy + line_h * 2 + 4,
            mid_w / 2,
            line_h / 2 + 8,
            &format!("{}", now.year()),
            muted,
            self.font_lg,
            false,
        );

        // Mini month calendar grid scaled to right side
        if show_mini_month && w > 300 && h > 110 {
            let cell_w = (w / 22).clamp(22, 34);
            let cell_h = (h / 9).clamp(18, 32);
            let grid_w = cell_w * 7;
            let gx = x + w - grid_w - pad_x / 2;
            let gy = iy + 4;
            let days = days_in_month(now.year(), now.month());
            let first_wd = NaiveDate::from_ymd_opt(now.year(), now.month(), 1)
                .map(|d| d.weekday().num_days_from_monday())
                .unwrap_or(0);
            for d in 1..=days {
                let slot = first_wd + (d - 1);
                let col = (slot % 7) as i32;
                let row = (slot / 7) as i32;
                let col_c = if d == now.day() { accent } else { text_col };
                self.draw_text(
                    gx + col * cell_w,
                    gy + row * cell_h,
                    cell_w,
                    cell_h,
                    &format!("{:02}", d),
                    col_c,
                    self.font_cal_grid,
                    false,
                );
            }
            let _ = muted;
        }
    }

    unsafe fn draw_log(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        entries: &VecDeque<LogEntry>,
        accent: u32,
        text_col: u32,
        muted: u32,
    ) {
        let ix = x + 10;
        let iy = y + 8;
        let iw = w - 20;
        let col_time_w = (iw / 6).clamp(70, 96);
        let col_id_w = (iw / 7).clamp(64, 88);
        let col_task_x = ix + col_time_w + col_id_w + 12;

        self.fill_rect(ix, iy, iw, 22, 0x00523E46);
        self.draw_text(ix + 6, iy, col_time_w, 22, "TIME", text_col, self.font_sm, false);
        self.draw_text(ix + col_time_w + 8, iy, col_id_w, 22, "ID", text_col, self.font_sm, false);
        self.draw_text(col_task_x, iy, iw - (col_task_x - ix) - 4, 22, "TASK", text_col, self.font_sm, false);

        let mut row_y = iy + 26;
        let row_h = 19;
        for entry in entries.iter().rev() {
            if row_y + row_h > y + h - 6 {
                break;
            }
            self.draw_text(ix + 6, row_y, col_time_w, row_h, &entry.time, muted, self.font_sm, false);
            self.draw_text(ix + col_time_w + 8, row_y, col_id_w, row_h, &entry.id, accent, self.font_sm, false);
            self.draw_text(col_task_x, row_y, iw - (col_task_x - ix) - 4, row_h, &entry.task, text_col, self.font_sm, false);
            row_y += row_h;
        }
    }

    unsafe fn draw_numbers(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        grid: &[Vec<(String, bool)>],
        accent: u32,
        text_col: u32,
    ) {
        if grid.is_empty() {
            return;
        }
        let ix = x + 10;
        let iy = y + 8;
        let cols = grid[0].len().max(1) as i32;
        let col_w = (w - 20) / cols;
        let row_h = ((h - 16) / grid.len().max(1) as i32).clamp(14, 20);

        for (r, row) in grid.iter().enumerate() {
            let ry = iy + r as i32 * row_h;
            if ry + row_h > y + h {
                break;
            }
            for (c, (val, hi)) in row.iter().enumerate() {
                self.draw_text(
                    ix + c as i32 * col_w,
                    ry,
                    col_w,
                    row_h,
                    val,
                    if *hi { accent } else { text_col },
                    self.font_sm,
                    false,
                );
            }
        }
    }

    unsafe fn draw_16bit_sun(&self, cx: i32, cy: i32, accent: u32) {
        let gold = 0x0064DCFF; // warm 16-bit gold (COLORREF 0x00BBGGRR)
        let core = 0x00B4F5FF;
        // Outer glow & core disk
        self.fill_rect(cx - 8, cy - 8, 16, 16, accent);
        self.fill_rect(cx - 6, cy - 6, 12, 12, gold);
        self.fill_rect(cx - 3, cy - 3, 6, 6, core);
        // 8 pixel rays (cardinal + diagonal)
        for &(dx, dy, rw, rh) in &[
            (-2, -16, 4, 6),
            (-2, 10, 4, 6),
            (-16, -2, 6, 4),
            (10, -2, 6, 4),
            (-12, -12, 4, 4),
            (8, -12, 4, 4),
            (-12, 8, 4, 4),
            (8, 8, 4, 4),
        ] {
            self.fill_rect(cx + dx, cy + dy, rw, rh, gold);
        }
    }

    unsafe fn draw_16bit_moon(&self, cx: i32, cy: i32, accent: u32, star_col: u32) {
        let moon_light = 0x00FFE8C8; // soft cyan-silver moonlight
        let moon_mid = 0x00E890C0;
        let bg = 0x000C0406;
        // 16-bit crescent moon
        self.fill_rect(cx - 10, cy - 10, 20, 20, moon_mid);
        self.fill_rect(cx - 8, cy - 8, 16, 16, moon_light);
        // Carve inner crescent shadow
        self.fill_rect(cx - 2, cy - 10, 12, 14, bg);
        self.fill_rect(cx + 2, cy - 6, 8, 10, bg);
        // Tiny 16-bit twinkling stars around moon
        self.fill_rect(cx + 12, cy - 12, 3, 3, star_col);
        self.fill_rect(cx + 14, cy + 4, 2, 2, accent);
        self.fill_rect(cx - 14, cy + 10, 2, 2, star_col);
    }

    unsafe fn draw_world_clock(
        &self,
        x: i32,
        y: i32,
        w: i32,
        _h: i32,
        zones: &[TimezoneEntry],
        accent: u32,
        text_col: u32,
        muted: u32,
    ) {
        if zones.is_empty() {
            return;
        }
        let col_w = (w - 24) / zones.len() as i32;
        let utc_now = chrono::Utc::now();
        for (i, z) in zones.iter().enumerate() {
            let zx = x + 14 + i as i32 * col_w;
            let tz: Tz = z.tz.parse().unwrap_or(chrono_tz::UTC);
            let lt = utc_now.with_timezone(&tz);
            self.draw_text(zx, y + 12, col_w, 24, &z.label, text_col, self.font_lg, false);
            self.draw_text(zx, y + 40, col_w, 30, &lt.format("%H:%M:%S").to_string(), accent, self.font_xl, false);
            self.draw_text(zx, y + 74, col_w, 20, &lt.format("%d %B").to_string(), muted, self.font_md, false);
        }
    }

    unsafe fn draw_countdown(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        targets: &[CountdownTarget],
        accent: u32,
        text_col: u32,
        muted: u32,
    ) {
        let now = Local::now();
        let mut cy = y + 12;
        for (idx, t) in targets.iter().enumerate() {
            if cy + 40 > y + h {
                break;
            }
            self.draw_text(x + 14, cy, w - 28, 20, &t.label, text_col, self.font_md, false);
            let msg = match DateTime::parse_from_rfc3339(&t.target_iso) {
                Ok(dt) => {
                    let diff = dt.signed_duration_since(now);
                    if diff.num_seconds() <= 0 {
                        "COUNTDOWN EXPIRED".to_string()
                    } else {
                        format!(
                            "{}D {:02}:{:02}:{:02}",
                            diff.num_days(),
                            diff.num_hours() % 24,
                            diff.num_minutes() % 60,
                            diff.num_seconds() % 60
                        )
                    }
                }
                Err(_) => "INVALID DATE".to_string(),
            };
            self.draw_text(
                x + 14,
                cy + 22,
                w - 28,
                20,
                &msg,
                if idx == 0 { accent } else { muted },
                self.font_md,
                false,
            );
            cy += 52;
        }
    }
}

impl Drop for GdiBackbuffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteObject(self.font_sm);
            let _ = DeleteObject(self.font_md);
            let _ = DeleteObject(self.font_lg);
            let _ = DeleteObject(self.font_xl);
            let _ = DeleteObject(self.font_cal_clock);
            let _ = DeleteObject(self.font_cal_month);
            let _ = DeleteObject(self.font_cal_grid);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

unsafe fn create_d3d11_swapchain(
    hwnd: HWND,
    width: u32,
    height: u32,
) -> (Option<ID3D11DeviceContext>, Option<IDXGISwapChain1>) {
    let mut device: Option<ID3D11Device> = None;
    let mut context: Option<ID3D11DeviceContext> = None;
    if D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        None,
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut device),
        None,
        Some(&mut context),
    )
    .is_err()
    {
        return (None, None);
    }

    let Some(dev) = device else {
        return (None, None);
    };
    let Ok(dxgi_dev) = dev.cast::<IDXGIDevice>() else {
        return (None, None);
    };
    let Ok(adapter) = dxgi_dev.GetParent::<IDXGIAdapter>() else {
        return (None, None);
    };
    let Ok(factory) = adapter.GetParent::<IDXGIFactory2>() else {
        return (None, None);
    };

    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: width,
        Height: height,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        ..Default::default()
    };

    let sc = factory
        .CreateSwapChainForHwnd(&dev, hwnd, &desc, None, None)
        .ok();
    crate::win32::workerw::debug_log(&format!("create_d3d11_swapchain: ok={}", sc.is_some()));
    (context, sc)
}

fn rgb(rgba: [u8; 4]) -> u32 {
    // Win32 COLORREF is 0x00BBGGRR
    ((rgba[2] as u32) << 16) | ((rgba[1] as u32) << 8) | (rgba[0] as u32)
}

unsafe fn create_mono_font(height: i32, bold: bool) -> HFONT {
    let face: Vec<u16> = "Consolas\0".encode_utf16().collect();
    CreateFontW(
        height,
        0,
        0,
        0,
        if bold { 700 } else { 400 },
        0,
        0,
        0,
        1,
        0,
        0,
        3, // NONANTIALIASED_QUALITY for sharp retro look
        49, // FIXED_PITCH | FF_MODERN
        PCWSTR(face.as_ptr()),
    )
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    next.and_then(|d| d.pred_opt()).map(|d| d.day()).unwrap_or(30)
}
