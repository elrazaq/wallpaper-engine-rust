use gif::{ColorOutput, DecodeOptions, Decoder, DisposalMethod};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub struct StreamingGif {
    path: PathBuf,
    decoder: Decoder<BufReader<File>>,
    pub width: u32,
    pub height: u32,
    /// Single composited RGBA canvas in RAM (zero multi-frame bloat)
    canvas: Vec<u8>,
    previous_canvas: Vec<u8>,
    last_disposal: DisposalMethod,
    last_rect: (u16, u16, u16, u16),
    next_frame_at: Instant,
    has_first_frame: bool,
}

impl StreamingGif {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let decoder = Self::create_decoder(path)?;
        let width = decoder.width() as u32;
        let height = decoder.height() as u32;
        let buf_len = (width * height * 4) as usize;
        Ok(Self {
            path: path.to_path_buf(),
            decoder,
            width,
            height,
            canvas: vec![0; buf_len],
            previous_canvas: Vec::new(),
            last_disposal: DisposalMethod::Keep,
            last_rect: (0, 0, 0, 0),
            next_frame_at: Instant::now(),
            has_first_frame: false,
        })
    }

    fn create_decoder(path: &Path) -> Result<Decoder<BufReader<File>>, Box<dyn std::error::Error>> {
        let file = File::open(path)?;
        let mut opts = DecodeOptions::new();
        opts.set_color_output(ColorOutput::RGBA);
        let decoder = opts.read_info(BufReader::new(file))?;
        Ok(decoder)
    }

    /// Advances the GIF if due. Returns `Some(&[u8])` when a new RGBA frame is ready to upload to GPU.
    pub fn poll_frame(&mut self, now: Instant) -> Option<&[u8]> {
        if self.has_first_frame && now < self.next_frame_at {
            return None;
        }

        let frame_opt = match self.decoder.read_next_frame() {
            Ok(Some(f)) => Some(f.clone()),
            Ok(None) | Err(_) => {
                // Loop from beginning
                if let Ok(new_dec) = Self::create_decoder(&self.path) {
                    self.decoder = new_dec;
                    self.canvas.fill(0);
                    self.last_disposal = DisposalMethod::Keep;
                    self.decoder.read_next_frame().ok().flatten().cloned()
                } else {
                    None
                }
            }
        };

        let frame = frame_opt?;

        // Apply disposal of previous frame before drawing new frame
        match self.last_disposal {
            DisposalMethod::Background => {
                let (lx, ly, lw, lh) = self.last_rect;
                for row in ly..(ly.saturating_add(lh)).min(self.height as u16) {
                    for col in lx..(lx.saturating_add(lw)).min(self.width as u16) {
                        let idx = ((row as u32 * self.width + col as u32) * 4) as usize;
                        if idx + 3 < self.canvas.len() {
                            self.canvas[idx..idx + 4].fill(0);
                        }
                    }
                }
            }
            DisposalMethod::Previous if !self.previous_canvas.is_empty() => {
                self.canvas.copy_from_slice(&self.previous_canvas);
            }
            _ => {}
        }

        if frame.dispose == DisposalMethod::Previous {
            if self.previous_canvas.len() != self.canvas.len() {
                self.previous_canvas.resize(self.canvas.len(), 0);
            }
            self.previous_canvas.copy_from_slice(&self.canvas);
        }

        // Composite current frame onto canvas
        let fw = frame.width as u32;
        let fh = frame.height as u32;
        let fx = frame.left as u32;
        let fy = frame.top as u32;
        let buf = &frame.buffer;

        for row in 0..fh {
            let cy = fy + row;
            if cy >= self.height {
                continue;
            }
            for col in 0..fw {
                let cx = fx + col;
                if cx >= self.width {
                    continue;
                }
                let src_idx = ((row * fw + col) * 4) as usize;
                let dst_idx = ((cy * self.width + cx) * 4) as usize;
                if src_idx + 3 < buf.len() && dst_idx + 3 < self.canvas.len() {
                    let a = buf[src_idx + 3];
                    if a > 0 {
                        self.canvas[dst_idx..dst_idx + 4].copy_from_slice(&buf[src_idx..src_idx + 4]);
                    }
                }
            }
        }

        self.last_disposal = frame.dispose;
        self.last_rect = (frame.left, frame.top, frame.width, frame.height);

        // GIF delay is in 10ms units; clamp <20ms to 100ms per browser convention
        let delay_ms = if frame.delay < 2 { 100 } else { frame.delay as u64 * 10 };
        self.next_frame_at = now + Duration::from_millis(delay_ms);
        self.has_first_frame = true;

        Some(&self.canvas)
    }

    pub fn current_rgba(&self) -> &[u8] {
        &self.canvas
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gif::{Encoder, Frame, Repeat};

    #[test]
    fn streaming_gif_decodes_and_loops() {
        let dir = std::env::temp_dir();
        let path = dir.join("test_stream_gif.gif");
        {
            let mut file = File::create(&path).unwrap();
            let mut enc = Encoder::new(&mut file, 2, 2, &[0, 0, 0, 255, 0, 255]).unwrap();
            enc.set_repeat(Repeat::Infinite).unwrap();
            let mut f1 = Frame::from_indexed_pixels(2, 2, [0, 0, 0, 0], None);
            f1.delay = 5;
            let mut f2 = Frame::from_indexed_pixels(2, 2, [1, 1, 1, 1], None);
            f2.delay = 5;
            enc.write_frame(&f1).unwrap();
            enc.write_frame(&f2).unwrap();
        }

        let mut sg = StreamingGif::open(&path).unwrap();
        let t0 = Instant::now();
        let frame1 = sg.poll_frame(t0).unwrap().to_vec();
        assert_eq!(&frame1[0..4], &[0, 0, 0, 255]);
        // Before delay expires -> None
        assert!(sg.poll_frame(t0 + Duration::from_millis(10)).is_none());
        // After delay expires -> frame 2
        let frame2 = sg.poll_frame(t0 + Duration::from_millis(60)).unwrap().to_vec();
        assert_eq!(&frame2[0..4], &[255, 0, 255, 255]);

        let _ = std::fs::remove_file(&path);
    }
}
