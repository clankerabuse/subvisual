use super::motion::Motion;
use std::f32::consts::PI;

const INK: [u8; 3] = [5, 5, 12];
const PALETTE: [[u8; 3]; 8] = [
    [38, 145, 211],
    [27, 86, 211],
    [25, 65, 201],
    [44, 130, 179],
    [211, 30, 19],
    [165, 17, 16],
    [249, 193, 64],
    [235, 165, 46],
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) >> 32) as u32
    }

    fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16777216.
    }
}

struct Strip {
    x: f32,
    y: f32,
    subject: bool,
    color: [u8; 3],
    stamp: usize,
}

struct Pixel {
    x: i32,
    y: i32,
    alpha: u16,
}

// Precompute antialiased, slightly rounded rectangles at different angles.
// Only the centers move. Neither the artwork nor its sharpness gets warped.
fn stamps(size: f32) -> Vec<Vec<Pixel>> {
    let radius = (size * 0.65).ceil() as i32 + 1;
    let mut stamps = Vec::new();
    for length in [0.89, 1.0, 1.11] {
        for angle in 0..120 {
            let (s, c) = (angle as f32 * PI / 120.).sin_cos();
            let mut pixels = Vec::new();
            for y in -radius..=radius {
                for x in -radius..=radius {
                    let u = (x as f32 * c + y as f32 * s).abs();
                    let v = (y as f32 * c - x as f32 * s).abs();
                    let corner = size * 0.05;
                    let a = u - size * length * 0.5 + corner;
                    let b = v - size * 0.126 + corner;
                    let dist = a.max(b).min(0.) + a.max(0.).hypot(b.max(0.)) - corner;
                    let feather = (size * 0.155).max(1.25);
                    let alpha = (256. * (0.5 - dist / feather).clamp(0., 1.)).round() as u16;
                    if alpha > 0 {
                        pixels.push(Pixel { x, y, alpha });
                    }
                }
            }
            stamps.push(pixels);
        }
    }
    stamps
}

pub struct Texture {
    width: usize,
    height: usize,
    margin: f32,
    speed: f32,
    strips: Vec<Strip>,
    stamps: Vec<Vec<Pixel>>,
    motion: Motion,
}

fn wrap(v: f32, length: usize, margin: f32) -> f32 {
    let span = length as f32 + 2. * margin;
    if v < -margin {
        v + span
    } else if v >= length as f32 + margin {
        v - span
    } else {
        v
    }
}

impl Texture {
    pub fn new(width: usize, height: usize, seed: u64) -> Self {
        let short = width.min(height) as f32;
        let size = (short * 21. / 1106.).max(5.);
        let margin = size.ceil();
        let w = width as f32 + 2. * margin;
        let h = height as f32 + 2. * margin;
        let stamps = stamps(size);
        let mut rng = Random(seed);
        let count = (2. * 0.87 * w * h / (size * size * 0.252)).round() as usize;
        let strips = (0..count)
            .map(|_| {
                let color = PALETTE[rng.next() as usize % PALETTE.len()];
                let light = 0.58 + rng.unit() * 0.47;
                Strip {
                    x: rng.unit() * w - margin,
                    y: rng.unit() * h - margin,
                    subject: rng.next() & 1 == 1,
                    color: color.map(|c| (c as f32 * light).round() as u8),
                    stamp: rng.next() as usize % stamps.len(),
                }
            })
            .collect();
        Self {
            width,
            height,
            margin,
            strips,
            stamps,
            speed: (short * 8. / 1106.).round().max(1.),
            motion: Motion::new(width, height),
        }
    }

    pub fn render(&mut self, mask: &[u8], rgb: &mut [u8]) {
        let (w, h) = (self.width, self.height);
        assert_eq!(mask.len(), w * h);
        assert_eq!(rgb.len(), 3 * w * h);
        self.motion.update(mask);
        let (pixels, _) = rgb.as_chunks_mut::<3>();
        pixels.fill(INK);
        // Independent uniform centers, interleaved in random depth order.
        // Select whole strips by center. This avoids clipped ends, dark seams
        // and a systematic difference in overlap density at the boundary.
        for strip in &mut self.strips {
            if strip.subject {
                // Preserve motion contrast even for a mask panning left at
                // exactly the background velocity.
                let dx = self
                    .motion
                    .dx(strip.y)
                    .clamp(-0.48 * self.speed, 1.5 * self.speed);
                strip.x = wrap(strip.x + dx, w, self.margin);
                let dy = self
                    .motion
                    .dy(strip.x)
                    .clamp(-1.5 * self.speed, 1.5 * self.speed);
                strip.y = wrap(strip.y + dy, h, self.margin);
            } else {
                strip.x = wrap(strip.x - self.speed, w, self.margin);
            }
            let cx = strip.x.floor() as i32;
            let cy = strip.y.floor() as i32;
            let mx = cx.clamp(0, w as i32 - 1) as usize;
            let my = cy.clamp(0, h as i32 - 1) as usize;
            if (mask[my * w + mx] != 0) != strip.subject {
                continue;
            }
            for p in &self.stamps[strip.stamp] {
                let x = (cx + p.x) as usize;
                let y = (cy + p.y) as usize;
                if x < w && y < h {
                    let dest = &mut pixels[y * w + x];
                    for (d, src) in dest.iter_mut().zip(strip.color) {
                        *d = ((u16::from(*d) * (256 - p.alpha) + u16::from(src) * p.alpha) >> 8)
                            as u8;
                    }
                }
            }
        }
    }
}
