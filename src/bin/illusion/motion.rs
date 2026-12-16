//! Estimate movement from a changing binary silhouette. Each horizontal
//! scanline slides in x, then each column slides in y. Both maps preserve
//! area, so even a folding wing cannot bunch particles up or open a gap.

#[derive(Default, Clone, Copy)]
struct Equation {
    weight: f32,
    rhs: f32,
}

// Minimize the squared edge-motion residuals plus the squared differences
// between neighboring shifts. The resulting linear system is tridiagonal.
fn smooth(eq: &mut [Equation], out: &mut [f32]) {
    const TENSION: f32 = 6.0;
    let last = eq.len() - 1;
    for i in 0..=last {
        let mut diagonal = eq[i].weight + 0.002;
        if i < last {
            diagonal += TENSION;
        }
        if i > 0 {
            diagonal += TENSION * (1.0 - eq[i - 1].weight);
            eq[i].rhs += TENSION * eq[i - 1].rhs;
        }
        eq[i].weight = TENSION / diagonal;
        eq[i].rhs /= diagonal;
    }
    out[last] = eq[last].rhs;
    for i in (0..last).rev() {
        out[i] = eq[i].rhs + eq[i].weight * out[i + 1];
    }
}

pub struct Motion {
    width: usize,
    cell: usize,
    prev: Vec<f32>,
    curr: Vec<f32>,
    rows: Vec<f32>,
    cols: Vec<f32>,
    horizontal: Vec<f32>,
    vertical: Vec<f32>,
    equations: Vec<Equation>,
}

impl Motion {
    pub fn new(w: usize, h: usize) -> Self {
        let cell = (w.min(h) / 100).max(2);
        let nx = w.div_ceil(cell);
        let ny = h.div_ceil(cell);
        Self {
            width: w,
            cell,
            prev: vec![0.; nx * ny],
            curr: vec![0.; nx * ny],
            rows: vec![0.; ny],
            cols: vec![0.; nx],
            horizontal: vec![0.; ny],
            vertical: vec![0.; nx],
            equations: vec![Equation::default(); nx.max(ny)],
        }
    }

    pub fn update(&mut self, mask: &[u8]) {
        let nx = self.cols.len();
        let ny = self.rows.len();
        let scale = 1.0 / (self.cell * self.cell) as f32;
        self.curr.fill(0.);
        for (y, row) in mask.chunks_exact(self.width).enumerate() {
            for (x, block) in row.chunks(self.cell).enumerate() {
                let count: u32 = block.iter().map(|&v| u32::from(v)).sum();
                self.curr[y / self.cell * nx + x] += count as f32 * scale;
            }
        }
        // Slightly soften the pooled edges to stabilize the derivative when
        // a boundary crosses a cell or the input contains compression noise.
        for row in self.curr.chunks_exact_mut(nx) {
            let mut left = row[0];
            for x in 1..nx - 1 {
                let center = row[x];
                row[x] = (left + 2. * center + row[x + 1]) * 0.25;
                left = center;
            }
        }
        for x in 0..nx {
            let mut above = self.curr[x];
            for y in 1..ny - 1 {
                let i = y * nx + x;
                let center = self.curr[i];
                self.curr[i] = (above + 2. * center + self.curr[i + nx]) * 0.25;
                above = center;
            }
        }
        self.rows.fill(0.);
        self.cols.fill(0.);
        if self.prev != self.curr
            && self.prev.iter().any(|&v| v > 0.)
            && self.curr.iter().any(|&v| v > 0.)
        {
            // Linearized brightness constancy on the pooled mask:
            // gx * row_shift[y] + gy * col_shift[x] = previous - current.
            // Alternate the axes to separate vertical and horizontal motion.
            for axis in 0..6 {
                let horizontal = axis % 2 == 0;
                self.equations.fill(Equation::default());
                let sum = |i: usize| self.curr[i] + self.prev[i];
                for y in 1..ny - 1 {
                    for x in 1..nx - 1 {
                        let i = y * nx + x;
                        let gx = (sum(i + 1) - sum(i - 1)) * 0.25;
                        let gy = (sum(i + nx) - sum(i - nx)) * 0.25;
                        let (j, gradient, other) = if horizontal {
                            (y, gx, gy * self.cols[x])
                        } else {
                            (x, gy, gx * self.rows[y])
                        };
                        let eq = &mut self.equations[j];
                        eq.weight += gradient * gradient;
                        eq.rhs += gradient * (self.prev[i] - self.curr[i] - other);
                    }
                }
                let shifts = if horizontal {
                    &mut self.rows
                } else {
                    &mut self.cols
                };
                smooth(&mut self.equations[..shifts.len()], shifts);
            }
        }
        // Spread the impulses from repeated 24/30 fps source frames across
        // adjacent output frames. The silhouette itself remains on time.
        for (velocity, raw) in self
            .horizontal
            .iter_mut()
            .zip(&self.rows)
            .chain(self.vertical.iter_mut().zip(&self.cols))
        {
            *velocity += 0.38 * (raw - *velocity);
        }
        std::mem::swap(&mut self.curr, &mut self.prev);
    }

    fn sample(&self, values: &[f32], coord: f32) -> f32 {
        let cell = self.cell as f32;
        let t = (coord / cell - 0.5).clamp(0., (values.len() - 1) as f32);
        let left = t as usize;
        let right = (left + 1).min(values.len() - 1);
        (values[left] + (values[right] - values[left]) * t.fract()) * cell
    }

    pub fn dx(&self, y: f32) -> f32 {
        self.sample(&self.horizontal, y)
    }

    pub fn dy(&self, x: f32) -> f32 {
        self.sample(&self.vertical, x)
    }
}
