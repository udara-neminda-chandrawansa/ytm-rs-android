//! Placeholder cover art: a two-tone gradient with rings, picked from the title.
//! Real thumbnails would come through the `frust-network-image` plugin.

use frust::ImageSource;

const SIZE: u32 = 192;

const PALETTE: [([u8; 3], [u8; 3]); 8] = [
    ([255, 94, 98], [64, 24, 72]),
    ([62, 142, 222], [14, 24, 62]),
    ([250, 176, 59], [122, 38, 40]),
    ([74, 196, 160], [16, 48, 64]),
    ([170, 108, 232], [34, 18, 66]),
    ([236, 100, 160], [48, 20, 52]),
    ([150, 190, 90], [26, 46, 34]),
    ([120, 130, 160], [22, 22, 32]),
];

fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

pub fn cover(key: &str) -> ImageSource {
    let h = hash(key);
    let (a, b) = PALETTE[(h % PALETTE.len() as u64) as usize];
    let cx = 0.15 + ((h >> 8) % 70) as f32 / 100.0;
    let cy = 0.15 + ((h >> 16) % 70) as f32 / 100.0;
    let rings = 3.0 + ((h >> 24) % 5) as f32;
    let mut px = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (u, v) = (x as f32 / SIZE as f32, y as f32 / SIZE as f32);
            let t = ((u + v) / 2.0).clamp(0.0, 1.0);
            let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
            let lift = if d < 0.45 && (d * rings * 6.0).sin() > 0.55 {
                1.22
            } else {
                1.0
            };
            for i in 0..3 {
                let c = f32::from(a[i]) * (1.0 - t) + f32::from(b[i]) * t;
                px.push((c * lift).min(255.0) as u8);
            }
            px.push(255);
        }
    }
    ImageSource::from_rgba8(px, SIZE, SIZE)
}
