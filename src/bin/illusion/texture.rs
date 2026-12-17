use std::f32::consts::PI;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[default]
    Confetti,
    Bubbles,
    Starfield,
    PixelRain,
    Fireflies,
}

struct Pattern {
    ink: [u8; 3],
    palette: [[u8; 3]; 8],
    size: f32,
    density: f32,
}

impl Style {
    // Density is the expected number of centers per unit area in each field.
    fn pattern(self, short: f32) -> Pattern {
        match self {
            Self::Confetti => Pattern {
                ink: [5, 5, 12],
                palette: [
                    [38, 145, 211],
                    [27, 86, 211],
                    [25, 65, 201],
                    [44, 130, 179],
                    [211, 30, 19],
                    [165, 17, 16],
                    [249, 193, 64],
                    [235, 165, 46],
                ],
                size: (short / 58.).max(5.),
                density: 0.87,
            },
            Self::Bubbles => Pattern {
                ink: [4, 15, 36],
                palette: [
                    [52, 201, 223],
                    [65, 169, 235],
                    [126, 225, 254],
                    [81, 227, 198],
                    [101, 123, 240],
                    [182, 148, 252],
                    [53, 139, 211],
                    [87, 185, 253],
                ],
                size: (short / 43.).max(7.),
                density: 1.65,
            },
            Self::Starfield => Pattern {
                ink: [14, 9, 37],
                palette: [
                    [239, 223, 250],
                    [137, 165, 254],
                    [115, 109, 212],
                    [185, 142, 251],
                    [123, 100, 182],
                    [220, 149, 224],
                    [152, 130, 231],
                    [96, 130, 217],
                ],
                size: (short / 49.).max(7.),
                density: 2.4,
            },
            Self::PixelRain => Pattern {
                ink: [3, 18, 19],
                palette: [
                    [22, 212, 120],
                    [20, 151, 101],
                    [61, 230, 137],
                    [51, 175, 131],
                    [115, 245, 172],
                    [23, 200, 166],
                    [76, 216, 84],
                    [11, 125, 94],
                ],
                size: (short / 38.).max(7.),
                density: 2.1,
            },
            Self::Fireflies => Pattern {
                ink: [22, 9, 16],
                palette: [
                    [251, 148, 40],
                    [255, 215, 85],
                    [247, 99, 41],
                    [252, 181, 43],
                    [248, 127, 32],
                    [255, 230, 134],
                    [230, 83, 46],
                    [243, 170, 61],
                ],
                size: (short / 51.).max(6.),
                density: 1.7,
            },
        }
    }

    // Translate an entire field. Mirroring this offset for the other field
    // keeps the motion coherent without changing the distribution of centers.
    fn offset(self, frame: i64, speed: i32) -> (i64, i64) {
        let travel = frame * i64::from(speed);
        match self {
            Self::Confetti => (travel, 0),
            Self::Bubbles => (0, -travel),
            Self::Starfield => (travel, -travel / 2),
            Self::PixelRain => (0, travel),
            Self::Fireflies => {
                let phase = (frame % 120) as f64 * TAU / 120.;
                let radius = f64::from(speed) * 120. / TAU;
                (
                    (radius * phase.sin()).round() as i64,
                    (radius * (1. - phase.cos())).round() as i64,
                )
            }
        }
    }
}

// Keep the generator and draw order in sync with web/particles.js.
struct Random(u32);
impl Random {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e3779b9);
        let mut z = self.0;
        z = (z ^ (z >> 16)).wrapping_mul(0x7feb352d);
        z = (z ^ (z >> 15)).wrapping_mul(0x846ca68b);
        z ^ (z >> 16)
    }
}

struct Particle {
    x: i32,
    y: i32,
    spin: i32,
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
// Rotation changes the stamp angle only, never its length or thickness.
fn confetti_stamps(size: f32) -> Vec<Vec<Pixel>> {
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

// Build a few sizes of each mark once. Only confetti needs rotated copies.
fn stamps(style: Style, size: f32) -> Vec<Vec<Pixel>> {
    let variants = match style {
        Style::Confetti => return confetti_stamps(size),
        Style::Bubbles => 4,
        Style::Starfield => 5,
        Style::PixelRain | Style::Fireflies => 3,
    };
    let radius = (size * 0.65).ceil() as i32 + 1;
    let block = (size * 0.25).round() as i32;
    let pitch = block + (size * 0.07).round().max(1.) as i32;
    let mut stamps = Vec::new();
    for variant in 0..variants {
        let scale = variant as f32;
        let mut pixels = Vec::new();
        for y in -radius..=radius {
            for x in -radius..=radius {
                let (u, v) = (x as f32, y as f32);
                let d = u.hypot(v);
                let opacity = match style {
                    Style::Bubbles => {
                        let r = size * (0.24 + scale * 0.085);
                        let rim = 0.5 + size * 0.055 - (d - r).abs();
                        let glint = 0.5 + size * 0.09 - (u + r * 0.52).hypot(v + r * 0.52);
                        (0.78 * rim.min(1.))
                            .max(glint)
                            .max(if d < r { 0.09 } else { 0. })
                    }
                    Style::Starfield if variant < 3 => 0.5 + size * (0.09 + 0.04 * scale) - d,
                    Style::Starfield => {
                        // Four tapered points with antialiased edges.
                        let r = size * (0.43 + (scale - 3.) * 0.15);
                        let edge = u.abs().max(v.abs()) + 3.2 * u.abs().min(v.abs());
                        0.5 + (r - edge) / 3.35
                    }
                    Style::PixelRain => {
                        let length = variant * pitch + block;
                        let row = y + length / 2;
                        let col = x + block / 2;
                        if (0..block).contains(&col)
                            && (0..length).contains(&row)
                            && row % pitch < block
                        {
                            1. - 0.28 * (variant - row / pitch) as f32
                        } else {
                            0.
                        }
                    }
                    Style::Fireflies => {
                        let r = size * (0.105 + scale * 0.045);
                        let halo = (1. - d / (3. * r)).max(0.);
                        (0.5 + r - d).max(0.65 * halo * halo)
                    }
                    Style::Confetti => unreachable!(),
                };
                let alpha = (256. * opacity.clamp(0., 1.)).round() as u16;
                if alpha > 0 {
                    pixels.push(Pixel { x, y, alpha });
                }
            }
        }
        stamps.push(pixels);
    }
    stamps
}

pub struct Texture {
    width: usize,
    height: usize,
    margin: i32,
    speed: i32,
    style: Style,
    ink: [u8; 3],
    particles: Vec<Particle>,
    stamps: Vec<Vec<Pixel>>,
    frame: i64,
}

impl Texture {
    pub fn new(width: usize, height: usize, seed: u64, style: Style) -> Self {
        let short = width.min(height) as f32;
        let Pattern {
            size,
            density,
            palette,
            ink,
        } = style.pattern(short);
        let margin = size.ceil();
        let w = width as f32 + 2. * margin;
        let h = height as f32 + 2. * margin;
        let stamps = stamps(style, size);
        let mut rng = Random((seed ^ (seed >> 32)) as u32);
        // Preserve the original strip area and rounding for existing seeds.
        let area = size * size * if style == Style::Confetti { 0.252 } else { 1. };
        let count = (2. * density * w * h / area).round() as usize;
        let particles = (0..count)
            .map(|_| {
                let color = palette[rng.next() as usize % palette.len()];
                let light = 0.68 + (rng.next() % 38) as f32 / 100.;
                Particle {
                    x: (rng.next() % w as u32) as i32,
                    y: (rng.next() % h as u32) as i32,
                    spin: (rng.next() % 7) as i32 - 3,
                    subject: rng.next() & 1 == 1,
                    color: color.map(|c| (c as f32 * light).round() as u8),
                    stamp: rng.next() as usize % stamps.len(),
                }
            })
            .collect();
        Self {
            width,
            height,
            margin: margin as i32,
            style,
            ink,
            particles,
            stamps,
            speed: (short / 165.).round().max(1.) as i32,
            frame: 0,
        }
    }

    pub fn render(&mut self, mask: &[u8], rgb: &mut [u8]) {
        let (w, h) = (self.width, self.height);
        assert_eq!(mask.len(), w * h);
        assert_eq!(rgb.len(), 3 * w * h);
        let frame = self.frame;
        self.frame += 1;
        let span_x = w as i32 + 2 * self.margin;
        let span_y = h as i32 + 2 * self.margin;
        let (dx, dy) = self.style.offset(frame, self.speed);
        let dx = (dx % i64::from(span_x)) as i32;
        let dy = (dy % i64::from(span_y)) as i32;
        let (pixels, _) = rgb.as_chunks_mut::<3>();
        pixels.fill(self.ink);
        // Independent uniform centers, interleaved in random depth order.
        // Select whole particles by center. This avoids clipped ends, dark seams
        // and a systematic difference in overlap density at the boundary.
        // Absolute positions depend only on time. A cut, pause or change in
        // silhouette cannot stretch, freeze or redirect either field.
        for piece in &self.particles {
            let sign = if piece.subject { 1 } else { -1 };
            let cx = (piece.x + sign * dx).rem_euclid(span_x) - self.margin;
            let cy = (piece.y + sign * dy).rem_euclid(span_y) - self.margin;
            let mx = cx.clamp(0, w as i32 - 1) as usize;
            let my = cy.clamp(0, h as i32 - 1) as usize;
            if (mask[my * w + mx] != 0) != piece.subject {
                continue;
            }
            let mut stamp = piece.stamp;
            if self.style == Style::Confetti {
                let turn = (frame * i64::from(piece.spin)).div_euclid(8);
                let angle = (stamp as i64 + turn).rem_euclid(120) as usize;
                stamp = stamp / 120 * 120 + angle;
            }
            for p in &self.stamps[stamp] {
                let x = (cx + p.x) as usize;
                let y = (cy + p.y) as usize;
                if x < w && y < h {
                    let dest = &mut pixels[y * w + x];
                    for (d, src) in dest.iter_mut().zip(piece.color) {
                        *d = ((u16::from(*d) * (256 - p.alpha) + u16::from(src) * p.alpha) >> 8)
                            as u8;
                    }
                }
            }
        }
    }
}
