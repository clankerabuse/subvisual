#[derive(Default)]
pub struct Matte {
    transparent: bool,
    background: Option<[u8; 3]>,
}

// Use the most common border color, coarsely quantized to tolerate video
// compression. Lock it across frames so a subject crossing an edge can't
// invert the effect. Either polarity of a black-and-white mask works.
fn border(pixels: &[[u8; 4]], width: usize) -> [u8; 3] {
    let mut counts = [0usize; 4096];
    let mut best = 0;
    let mut color = [0; 3];
    let mut vote = |&[r, g, b, _]: &[u8; 4]| {
        let key = usize::from(r >> 4) * 256 + usize::from(g >> 4) * 16 + usize::from(b >> 4);
        counts[key] += 1;
        if counts[key] > best {
            best = counts[key];
            color = [r, g, b];
        }
    };
    for row in pixels.chunks_exact(width) {
        vote(&row[0]);
        vote(&row[width - 1]);
    }
    for p in pixels[..width]
        .iter()
        .chain(&pixels[pixels.len() - width..])
    {
        vote(p);
    }
    color
}

impl Matte {
    pub fn extract(&mut self, rgba: &[u8], width: usize, mask: &mut [u8]) -> bool {
        let pixels = rgba.as_chunks::<4>().0;
        if !self.transparent && pixels.iter().any(|p| p[3] < 128) {
            self.transparent = true;
        }
        let background = *self.background.get_or_insert_with(|| border(pixels, width));
        let mut count = 0;
        for (p, m) in pixels.iter().zip(mask.iter_mut()) {
            *m = if self.transparent {
                u8::from(p[3] >= 128)
            } else {
                let [r, g, b] = background;
                let distance = p[0].abs_diff(r).max(p[1].abs_diff(g)).max(p[2].abs_diff(b));
                u8::from(distance >= 96)
            };
            count += usize::from(*m);
        }
        count > 0 && count < mask.len()
    }
}
