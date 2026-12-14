use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct MediaSessionInfo {
    pub title: String,
    pub artist: String,
    pub status: String,
    pub is_playing: bool,
    pub thumbnail_rgba: Option<(u32, u32, Vec<u8>)>,
    pub revision: u64,
}

pub struct SmtcMonitor {
    state: Arc<Mutex<MediaSessionInfo>>,
    running: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl SmtcMonitor {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(MediaSessionInfo::default()));
        let running = Arc::new(AtomicBool::new(true));
        let state_clone = Arc::clone(&state);
        let running_clone = Arc::clone(&running);

        let handle = thread::Builder::new()
            .name("smtc-monitor".to_string())
            .spawn(move || {
                run_smtc_loop(&state_clone, &running_clone);
            })
            .ok();

        Self {
            state,
            running,
            handle,
        }
    }

    pub fn snapshot(&self) -> MediaSessionInfo {
        self.state
            .try_lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

impl Drop for SmtcMonitor {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_smtc_loop(state: &Arc<Mutex<MediaSessionInfo>>, running: &Arc<AtomicBool>) {
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus,
    };
    use windows::Storage::Streams::{DataReader, InputStreamOptions};

    let Ok(manager_op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return;
    };
    let Ok(manager) = manager_op.get() else {
        return;
    };

    let mut last_key = String::new();
    let mut revision = 0u64;

    while running.load(Ordering::Relaxed) {
        if let Ok(session) = manager.GetCurrentSession() {
            let mut title = String::new();
            let mut artist = String::new();
            let mut status_str = "Idle".to_string();
            let mut is_playing = false;

            if let Ok(playback) = session.GetPlaybackInfo() {
                if let Ok(st) = playback.PlaybackStatus() {
                    is_playing = st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
                    status_str = match st {
                        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => {
                            "Playing".to_string()
                        }
                        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => {
                            "Paused".to_string()
                        }
                        GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped => {
                            "Stopped".to_string()
                        }
                        _ => "Idle".to_string(),
                    };
                }
            }

            let mut thumb_rgba: Option<(u32, u32, Vec<u8>)> = None;
            let mut should_update_thumb = false;

            if let Ok(props_op) = session.TryGetMediaPropertiesAsync() {
                if let Ok(props) = props_op.get() {
                    title = props.Title().map(|s| s.to_string()).unwrap_or_default();
                    artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();

                    let key = format!("{}|{}", title, artist);
                    if key != last_key {
                        last_key = key;
                        should_update_thumb = true;
                        if let Ok(thumb_ref) = props.Thumbnail() {
                            if let Ok(stream_op) = thumb_ref.OpenReadAsync() {
                                if let Ok(stream) = stream_op.get() {
                                    if let Ok(size) = stream.Size() {
                                        let byte_len = (size as usize).min(2 * 1024 * 1024);
                                        if byte_len > 0 {
                                            if let Ok(reader) = DataReader::CreateDataReader(&stream) {
                                                let _ = reader.SetInputStreamOptions(
                                                    InputStreamOptions::Partial,
                                                );
                                                if let Ok(load_op) = reader.LoadAsync(byte_len as u32) {
                                                    if let Ok(loaded) = load_op.get() {
                                                        let mut buf = vec![0u8; loaded as usize];
                                                        if reader.ReadBytes(&mut buf).is_ok() {
                                                            if let Ok(img) = image::load_from_memory(&buf) {
                                                                let small = img.thumbnail(128, 128).to_rgba8();
                                                                thumb_rgba = Some((
                                                                    small.width(),
                                                                    small.height(),
                                                                    small.into_raw(),
                                                                ));
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if let Ok(mut guard) = state.lock() {
                guard.title = title;
                guard.artist = artist;
                guard.status = status_str;
                guard.is_playing = is_playing;
                if should_update_thumb {
                    revision += 1;
                    guard.thumbnail_rgba = thumb_rgba;
                    guard.revision = revision;
                }
            }
        } else if let Ok(mut guard) = state.lock() {
            if !guard.title.is_empty() || guard.is_playing {
                guard.title.clear();
                guard.artist.clear();
                guard.status = "Idle".to_string();
                guard.is_playing = false;
                guard.thumbnail_rgba = None;
                revision += 1;
                guard.revision = revision;
                last_key.clear();
            }
        }

        thread::sleep(Duration::from_millis(500));
    }
}

/// Applies cyberpunk magenta/violet duotone + scanline tint to an RGBA thumbnail.
pub fn stylize_cyberpunk_rgba(width: u32, height: u32, rgba: &mut [u8]) {
    for y in 0..height {
        let scanline = if y % 2 == 0 { 1.0 } else { 0.72 };
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            if idx + 3 >= rgba.len() {
                continue;
            }
            let r = rgba[idx] as f32 / 255.0;
            let g = rgba[idx + 1] as f32 / 255.0;
            let b = rgba[idx + 2] as f32 / 255.0;
            let lum = (0.299 * r + 0.587 * g + 0.114 * b).powf(0.9);

            // Map luminance into deep purple -> bright neon magenta
            let nr = (lum * 255.0 * 1.05 * scanline).clamp(10.0, 255.0) as u8;
            let ng = (lum * 45.0 * scanline).clamp(0.0, 140.0) as u8;
            let nb = (lum * 235.0 * scanline + 25.0).clamp(20.0, 255.0) as u8;

            rgba[idx] = nr;
            rgba[idx + 1] = ng;
            rgba[idx + 2] = nb;
        }
    }
}
