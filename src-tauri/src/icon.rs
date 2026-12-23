//! Draws the VoiceDrop logo from `app-icon.svg` in code: for the tray, where its colors follow the
//! dictation state, and for `build.rs`, which needs an icon when `icons/` is empty.

type Rgb = [u8; 3];

pub const BLACK: Rgb = [0x11, 0x11, 0x11];
pub const WHITE: Rgb = [0xff, 0xff, 0xff];

/// The sound bars turn to mush below this size, so small icons show a larger plain drop instead.
const MIN_SIZE_WITH_BARS: u32 = 48;

/// Renders the logo as `size` x `size` RGBA pixels.
pub fn render(size: u32, plate: Rgb, drop: Rgb) -> Vec<u8> {
    const SAMPLES: u32 = 4;
    let with_bars = size >= MIN_SIZE_WITH_BARS;
    let step = 512.0 / (size * SAMPLES) as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);

    for py in 0..size {
        for px in 0..size {
            let mut plate_hits = 0u32;
            let mut drop_hits = 0u32;
            for i in 0..SAMPLES * SAMPLES {
                // Relative to the center of the 512 x 512 canvas of the SVG
                let x = ((px * SAMPLES + i % SAMPLES) as f32 + 0.5) * step - 256.0;
                let y = ((py * SAMPLES + i / SAMPLES) as f32 + 0.5) * step - 256.0;
                if !in_plate(x, y) {
                    continue;
                }
                plate_hits += 1;
                let hit = if with_bars {
                    in_drop(x, y) && !in_bars(x, y)
                } else {
                    in_drop(x / 1.25, y / 1.25)
                };
                drop_hits += u32::from(hit);
            }

            let mix = drop_hits as f32 / plate_hits.max(1) as f32;
            for channel in 0..3 {
                let (from, to) = (f32::from(plate[channel]), f32::from(drop[channel]));
                rgba.push((from + (to - from) * mix).round() as u8);
            }
            rgba.push((plate_hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }

    rgba
}

/// A superellipse, which is very close to the continuous corners in the SVG.
fn in_plate(x: f32, y: f32) -> bool {
    (x / 232.0).abs().powi(5) + (y / 232.0).abs().powi(5) <= 1.0
}

/// A circle at the bottom, with sides that follow the SVG's curve up to the tip.
fn in_drop(x: f32, y: f32) -> bool {
    const TIP: f32 = -160.0;
    const CENTER: f32 = 40.0;
    const RADIUS: f32 = 116.0;

    if y >= CENTER {
        return x.hypot(y - CENTER) <= RADIUS;
    }
    if y < TIP {
        return false;
    }

    let curve = |t: f32, p: [f32; 4]| {
        let u = 1.0 - t;
        u * u * u * p[0] + 3.0 * u * u * t * p[1] + 3.0 * u * t * t * p[2] + t * t * t * p[3]
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..12 {
        let mid = (low + high) / 2.0;
        if curve(mid, [TIP, -112.0, -40.0, CENTER]) < y {
            low = mid;
        } else {
            high = mid;
        }
    }
    x.abs() <= curve(low, [4.0, 42.0, RADIUS, RADIUS])
}

fn in_bars(x: f32, y: f32) -> bool {
    let bar = |center: f32, half_height: f32| {
        (x - center).hypot(((y - 40.0).abs() - half_height).max(0.0)) <= 13.0
    };
    bar(-50.0, 16.0) || bar(0.0, 50.0) || bar(50.0, 16.0)
}
