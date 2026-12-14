use gif::{Encoder, Frame, Repeat};
use std::fs::{self, File};
use std::path::Path;

/// Generates lightweight pixel-art animated GIFs in `assets/themes/cyberpunk/media/`
/// if they don't already exist, so the first run works out-of-the-box.
pub fn ensure_default_cyberpunk_assets() {
    let media_dir = Path::new("assets/themes/cyberpunk/media");
    let _ = fs::create_dir_all(media_dir);

    let city_left = media_dir.join("city_left.gif");
    if !city_left.exists() {
        let _ = generate_cyberpunk_city_gif(&city_left, 160, 180, true);
    }

    let city_right = media_dir.join("city_right.gif");
    if !city_right.exists() {
        let _ = generate_cyberpunk_city_gif(&city_right, 160, 180, false);
    }

    let eyes = media_dir.join("eyes.gif");
    if !eyes.exists() {
        let _ = generate_cyberpunk_eyes_gif(&eyes, 128, 128);
    }
}

fn generate_cyberpunk_city_gif(
    path: &Path,
    w: u16,
    h: u16,
    with_neon_sign: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    // 6-color cyberpunk palette: bg, building1, building2, magenta, cyan, rain
    let palette: [u8; 18] = [
        8, 6, 18,      // 0: night sky
        22, 16, 44,    // 1: building dark
        38, 22, 68,    // 2: building mid
        235, 0, 220,   // 3: neon magenta
        0, 225, 240,   // 4: neon cyan
        140, 90, 200,  // 5: rain / window dim
    ];

    let mut file = File::create(path)?;
    let mut enc = Encoder::new(&mut file, w, h, &palette)?;
    enc.set_repeat(Repeat::Infinite)?;

    for f_idx in 0..8u16 {
        let mut pixels = vec![0u8; (w * h) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = (y * w + x) as usize;
                // Skyline silhouette
                let b_height = match (x / 20) % 5 {
                    0 => 95,
                    1 => 130,
                    2 => 75,
                    3 => 145,
                    _ => 110,
                };
                if y > h.saturating_sub(b_height) {
                    pixels[idx] = if (x / 20) % 2 == 0 { 1 } else { 2 };
                    // Lit windows
                    if x % 6 == 2 && y % 8 == 3 {
                        pixels[idx] = if (x + y) % 5 == 0 { 3 } else { 4 };
                    }
                }
                // Neon sign
                if with_neon_sign && x > 105 && x < 140 && y > 45 && y < 85 {
                    if x == 106 || x == 139 || y == 46 || y == 84 {
                        pixels[idx] = if f_idx % 4 == 0 { 4 } else { 3 };
                    }
                }
                // Animated rain streaks
                if (x + y * 2) % 23 == 0 && (y + f_idx * 7) % 16 < 4 {
                    pixels[idx] = 5;
                }
            }
        }
        let mut frame = Frame::from_indexed_pixels(w, h, pixels, None);
        frame.delay = 10;
        enc.write_frame(&frame)?;
    }
    Ok(())
}

fn generate_cyberpunk_eyes_gif(
    path: &Path,
    w: u16,
    h: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let palette: [u8; 12] = [
        0, 0, 0,       // 0: black
        180, 0, 170,   // 1: magenta dim
        255, 40, 240,  // 2: neon pink
        255, 220, 255, // 3: eye highlight
    ];

    let mut file = File::create(path)?;
    let mut enc = Encoder::new(&mut file, w, h, &palette)?;
    enc.set_repeat(Repeat::Infinite)?;

    // 6 frames: open, open, half-blink, closed, half-blink, open
    let openness = [10i32, 10, 5, 1, 5, 10];
    for (idx_f, &open_h) in openness.iter().enumerate() {
        let mut pixels = vec![0u8; (w * h) as usize];
        let cy = (h / 2) as i32;
        for &cx in &[(w / 3) as i32, (2 * w / 3) as i32] {
            for dy in -open_h..=open_h {
                for dx in -18..=18i32 {
                    let norm = (dx as f32 / 18.0).powi(2) + (dy as f32 / (open_h.max(1) as f32)).powi(2);
                    if norm <= 1.0 {
                        let px = (cx + dx) as usize;
                        let py = (cy + dy) as usize;
                        if px < w as usize && py < h as usize {
                            let p_idx = py * w as usize + px;
                            let pupil = dx * dx + dy * dy <= 25;
                            pixels[p_idx] = if pupil {
                                if dx.abs() <= 2 && dy.abs() <= 2 { 3 } else { 2 }
                            } else {
                                1
                            };
                        }
                    }
                }
            }
        }
        let mut frame = Frame::from_indexed_pixels(w, h, pixels, None);
        frame.delay = if idx_f == 0 { 90 } else { 8 };
        enc.write_frame(&frame)?;
    }
    Ok(())
}
