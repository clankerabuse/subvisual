use crate::Args;
use std::f64::consts::TAU;

const STEPS: usize = 96;
const BG: [u8; 3] = [12, 15, 26];
const COLORS: [[u8; 3]; 8] = [
    [56, 155, 215],
    [44, 93, 193],
    [232, 79, 58],
    [244, 191, 72],
    [38, 117, 181],
    [48, 76, 161],
    [183, 53, 52],
    [204, 146, 59],
];

struct Piece {
    x: usize,
    y: usize,
    radius: usize,
    angle: usize,
    color: [u8; 3],
}

pub struct Field {
    pieces: Vec<Piece>,
    stamps: Vec<Vec<(i32, i32, u8)>>,
    period: usize,
    width: usize,
    height: usize,
    direction: crate::Direction,
}

// Keep the integer generator and stamp equations in sync with web/particles.js.
impl Field {
    pub fn new(a: &Args, period: usize) -> Self {
        let (w, h) = (a.width as usize, a.height as usize);
        let max = (a.dot_size as usize / 2).max(3).min(w.min(h) / 2);
        let min = (max * 3 / 5).max(3).min(max);
        let mut seed = (a.seed ^ (a.seed >> 32)) as u32;
        let mut random = |limit: usize| {
            seed = seed.wrapping_add(0x9e3779b9);
            let mut z = seed;
            z = (z ^ (z >> 16)).wrapping_mul(0x7feb352d);
            z = (z ^ (z >> 15)).wrapping_mul(0x846ca68b);
            (z ^ (z >> 16)) as usize % limit
        };
        let mut stamps = vec![Vec::new(); (max + 1) * STEPS];
        for r in min..=max {
            for angle in 0..STEPS {
                let (sin, cos) = (angle as f64 * TAU / STEPS as f64).sin_cos();
                let radius = r as f64;
                for j in 0..2 * r {
                    for i in 0..2 * r {
                        let x = i as f64 + 0.5 - radius;
                        let y = j as f64 + 0.5 - radius;
                        if x * x + y * y > radius * radius {
                            continue;
                        }
                        let u = (x * cos + y * sin) / radius;
                        let v = (y * cos - x * sin) / radius;
                        let dist = match a.texture.as_str() {
                            "circles" => (u * u + v * v).sqrt() - 0.72,
                            "triangles" => (0.866 * u.abs() + 0.5 * v).max(-v) - 0.46,
                            "diamonds" => (u.abs() + 1.28 * v.abs() - 0.96) * 0.62,
                            _ => (u.abs() - 0.84).max(v.abs() - 0.29),
                        };
                        let alpha = ((0.5 - dist * radius) * 255.0).round() as u8;
                        if alpha > 0 {
                            stamps[r * STEPS + angle].push((
                                i as i32 - r as i32,
                                j as i32 - r as i32,
                                alpha,
                            ));
                        }
                    }
                }
            }
        }
        let (tw, th) = if a.direction.vertical() {
            (w, period)
        } else {
            (period, h)
        };
        let mut occupied = vec![false; tw * th];
        let mut pieces = Vec::new();
        let attempts = tw * th * (a.density as usize).pow(2) / (900 * max * max);
        for _ in 0..attempts.max(1) {
            let radius = min + random(max - min + 1);
            let x = random(tw);
            let y = random(th);
            let angle = random(STEPS);
            let color = COLORS[random(COLORS.len())];
            let stamp = &stamps[radius * STEPS + angle];
            let index = |&(dx, dy, _): &(i32, i32, u8)| {
                (y as i32 + dy).rem_euclid(th as i32) as usize * tw
                    + (x as i32 + dx).rem_euclid(tw as i32) as usize
            };
            if stamp.iter().any(|pixel| occupied[index(pixel)]) {
                continue;
            }
            for pixel in stamp {
                occupied[index(pixel)] = true;
            }
            pieces.push(Piece {
                x,
                y,
                radius,
                angle,
                color,
            });
        }
        Self {
            pieces,
            stamps,
            period,
            width: w,
            height: h,
            direction: a.direction,
        }
    }

    pub fn render(&self, mask: &[u8], shifts: [usize; 2], out: &mut [u8]) {
        out.as_chunks_mut::<3>().0.fill(BG);
        let (w, h) = (self.width, self.height);
        let vertical = self.direction.vertical();
        let (tw, th) = if vertical {
            (w, self.period)
        } else {
            (self.period, h)
        };
        // Give background pieces priority at the mask boundary.
        for (layer, shift) in shifts.into_iter().enumerate() {
            let dx = if vertical { 0 } else { shift };
            let dy = if vertical { shift } else { 0 };
            for p in &self.pieces {
                let stamp = &self.stamps[p.radius * STEPS + p.angle];
                for y in ((p.y + dy) % th..h).step_by(th) {
                    for x in ((p.x + dx) % tw..w).step_by(tw) {
                        if mask[y * w + x] != layer as u8 {
                            continue;
                        }
                        let pixels = || {
                            stamp.iter().filter_map(|&(ox, oy, alpha)| {
                                let px = (x as i32 + ox) as usize;
                                let py = (y as i32 + oy) as usize;
                                (px < w && py < h).then(|| ((py * w + px) * 3, alpha))
                            })
                        };
                        if layer == 1 && pixels().any(|(dst, _)| out[dst..dst + 3] != BG) {
                            continue;
                        }
                        for (dst, alpha) in pixels() {
                            for k in 0..3 {
                                out[dst + k] = BG[k]
                                    + ((p.color[k] - BG[k]) as u16 * alpha as u16 / 255) as u8;
                            }
                        }
                    }
                }
            }
        }
    }
}
