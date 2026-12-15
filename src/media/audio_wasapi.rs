use rustfft::{num_complex::Complex, FftPlanner};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::Duration;

pub struct AudioSpectrum {
    bands: Arc<Mutex<Vec<f32>>>,
    running: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl AudioSpectrum {
    pub fn start(bar_count: usize) -> Self {
        let bands = Arc::new(Mutex::new(vec![0.0; bar_count.max(8)]));
        let running = Arc::new(AtomicBool::new(true));

        let bands_clone = Arc::clone(&bands);
        let running_clone = Arc::clone(&running);

        let handle = thread::Builder::new()
            .name("wasapi-loopback".to_string())
            .spawn(move || {
                #[cfg(windows)]
                {
                    if let Err(e) = run_wasapi_loop(&bands_clone, &running_clone, bar_count.max(8)) {
                        log::warn!("WASAPI loopback unavailable ({}), spectrum idle", e);
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = (bands_clone, running_clone);
                }
            })
            .ok();

        Self {
            bands,
            running,
            handle,
        }
    }

    pub fn get_bars(&self, out: &mut Vec<f32>) {
        if let Ok(guard) = self.bands.try_lock() {
            out.resize(guard.len(), 0.0);
            out.copy_from_slice(&guard);
        }
    }
}

impl Drop for AudioSpectrum {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

pub fn compute_spectrum_bars(samples: &[f32], bar_count: usize, prev_bars: &[f32]) -> Vec<f32> {
    const FFT_SIZE: usize = 1024;
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(FFT_SIZE);

    let mut buffer: Vec<Complex<f32>> = vec![Complex::new(0.0, 0.0); FFT_SIZE];
    let n = samples.len().min(FFT_SIZE);
    for i in 0..n {
        let hann = 0.5 * (1.0 - (2.0 * std::f32::consts::PI * i as f32 / (FFT_SIZE - 1) as f32).cos());
        buffer[i] = Complex::new(samples[i] * hann, 0.0);
    }

    fft.process(&mut buffer);

    let usable_bins = (FFT_SIZE / 2).min(340); // focus on 40Hz–16kHz where music & voice live
    let mut out = vec![0.0f32; bar_count];
    for b in 0..bar_count {
        let lo_frac = (b as f32 / bar_count as f32).powf(1.25);
        let hi_frac = ((b + 1) as f32 / bar_count as f32).powf(1.25);
        let start = ((lo_frac * usable_bins as f32) as usize).max(1).min(usable_bins - 1);
        let end = ((hi_frac * usable_bins as f32) as usize).max(start + 1).min(usable_bins);

        let mut peak = 0.0f32;
        for bin in start..end {
            // Slight high-frequency tilt so treble bars remain lively
            let tilt = 1.0 + (bin as f32 / usable_bins as f32) * 2.2;
            let mag = (buffer[bin].norm() * tilt) / (FFT_SIZE as f32 * 0.22);
            if mag > peak {
                peak = mag;
            }
        }

        let db_scaled = (peak * 6.0).ln_1p().clamp(0.0, 1.0);
        let prev = prev_bars.get(b).copied().unwrap_or(0.0);
        // Fast attack, smooth decay
        out[b] = if db_scaled > prev {
            prev * 0.35 + db_scaled * 0.65
        } else {
            prev * 0.82 + db_scaled * 0.18
        };
    }
    out
}

#[cfg(windows)]
fn run_wasapi_loop(
    bands: &Arc<Mutex<Vec<f32>>>,
    running: &Arc<AtomicBool>,
    bar_count: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    use windows::Win32::Media::Audio::{
        eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator,
        MMDeviceEnumerator, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole)?;
        let audio_client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;

        let mix_format_ptr = audio_client.GetMixFormat()?;
        let channels = (*mix_format_ptr).nChannels as usize;
        let bits_per_sample = (*mix_format_ptr).wBitsPerSample;

        // 100ns units: 100_000 = 10ms
        audio_client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            200_000,
            0,
            mix_format_ptr,
            None,
        )?;
        CoTaskMemFree(Some(mix_format_ptr as *const _));

        let capture: IAudioCaptureClient = audio_client.GetService()?;
        audio_client.Start()?;

        let mut ring: Vec<f32> = Vec::with_capacity(2048);
        let mut prev_bars = vec![0.0f32; bar_count];

        while running.load(Ordering::Relaxed) {
            thread::sleep(Duration::from_millis(16));
            let mut packet_len = capture.GetNextPacketSize()?;
            let mut got_audio = false;

            while packet_len > 0 {
                let mut data_ptr: *mut u8 = std::ptr::null_mut();
                let mut num_frames = 0u32;
                let mut flags = 0u32;
                capture.GetBuffer(&mut data_ptr, &mut num_frames, &mut flags, None, None)?;

                if !data_ptr.is_null() && num_frames > 0 && channels > 0 {
                    got_audio = true;
                    if bits_per_sample == 32 {
                        let floats = std::slice::from_raw_parts(
                            data_ptr as *const f32,
                            num_frames as usize * channels,
                        );
                        for frame in floats.chunks_exact(channels) {
                            let mono = frame.iter().sum::<f32>() / channels as f32;
                            ring.push(mono);
                        }
                    } else if bits_per_sample == 16 {
                        let ints = std::slice::from_raw_parts(
                            data_ptr as *const i16,
                            num_frames as usize * channels,
                        );
                        for frame in ints.chunks_exact(channels) {
                            let mono = frame.iter().map(|&s| s as f32 / 32768.0).sum::<f32>()
                                / channels as f32;
                            ring.push(mono);
                        }
                    }
                }

                capture.ReleaseBuffer(num_frames)?;
                packet_len = capture.GetNextPacketSize()?;
            }

            if ring.len() > 1024 {
                let excess = ring.len() - 1024;
                ring.drain(..excess);
            }

            if got_audio && !ring.is_empty() {
                prev_bars = compute_spectrum_bars(&ring, bar_count, &prev_bars);
            } else {
                // Smooth decay to zero when silent
                for b in &mut prev_bars {
                    *b *= 0.85;
                }
            }

            if let Ok(mut guard) = bands.try_lock() {
                guard.copy_from_slice(&prev_bars);
            }
        }

        let _ = audio_client.Stop();
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectrum_bars_detect_sine_wave() {
        let mut samples = vec![0.0f32; 1024];
        for (i, s) in samples.iter_mut().enumerate() {
            *s = (2.0 * std::f32::consts::PI * 40.0 * i as f32 / 1024.0).sin();
        }
        let prev = vec![0.0f32; 32];
        let bars = compute_spectrum_bars(&samples, 32, &prev);
        assert_eq!(bars.len(), 32);
        assert!(bars.iter().any(|&v| v > 0.1));
    }
}
