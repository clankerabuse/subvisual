pub(crate) mod audio;
pub use audio::AudioSource;
mod cmd_renderer;
mod particles;
use clap::Parser;
pub use cmd_renderer::{render_cmd, render_cmd_with_style, Style};
use image::{imageops::FilterType, RgbaImage};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy, Debug, Default, clap::ValueEnum, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Left,
    Right,
    Up,
    Down,
}

impl Direction {
    fn vertical(self) -> bool {
        matches!(self, Self::Up | Self::Down)
    }
    fn sign(self) -> i64 {
        if matches!(self, Self::Left | Self::Up) {
            -1
        } else {
            1
        }
    }
}

/// Render a motion-defined silhouette from a transparent PNG or keyed video.
#[derive(Parser, Debug)]
pub struct Args {
    /// Transparent PNG or video file
    #[arg(long)]
    pub input: PathBuf,
    /// Treat input as video and remove the key color
    #[arg(long)]
    pub video: bool,
    /// Output video path (requires ffmpeg)
    #[arg(long)]
    pub output: Option<PathBuf>,
    /// Save a single rendered frame as PNG
    #[arg(long)]
    pub still: Option<PathBuf>,
    #[arg(long, default_value_t = 0)]
    pub frame: u32,
    #[arg(long, default_value_t = 1280)]
    pub width: u32,
    #[arg(long, default_value_t = 720)]
    pub height: u32,
    #[arg(long, default_value_t = 60)]
    pub fps: u32,
    #[arg(long, default_value_t = 8)]
    pub seconds: u32,
    #[arg(long, default_value_t = 42)]
    pub seed: u64,
    /// Dot width or maximum particle diameter in pixels
    #[arg(long, default_value_t = 3)]
    pub dot_size: u32,
    /// Texture primitive: dots, confetti, circles, triangles, or diamonds
    #[arg(long, default_value = "dots")]
    pub texture: String,
    /// Light cell percentage or particle packing density
    #[arg(long, default_value_t = 50)]
    pub density: u32,
    /// Travel direction for both layers
    #[arg(long, value_enum, default_value = "left")]
    pub direction: Direction,
    /// Target travel speed in pixels per frame
    #[arg(long, default_value_t = 4)]
    pub speed: u32,
    /// Background speed in pixels per frame (zero stops it)
    #[arg(long, default_value_t = 1)]
    pub background_speed: u32,
    /// Key color as six hexadecimal RGB digits
    #[arg(long, default_value = "00FF00")]
    pub key: String,
    /// Euclidean RGB distance from the key to remove
    #[arg(long, default_value_t = 95.0)]
    pub tolerance: f32,
}

fn validate(a: &Args) -> Result<()> {
    if a.width < 2
        || a.height < 2
        || !a.width.is_multiple_of(2)
        || !a.height.is_multiple_of(2)
        || a.width > 4096
        || a.height > 4096
    {
        return Err("Dimensions must be even and between 2 and 4096".into());
    }
    if a.fps == 0
        || a.fps > 120
        || a.seconds == 0
        || a.seconds > 3600
        || a.dot_size == 0
        || a.dot_size > 64
        || !(1..=99).contains(&a.density)
        || a.speed == 0
        || a.speed > 128
        || a.background_speed > 128
    {
        return Err("Invalid fps, duration, dot size, or speed".into());
    }
    if !matches!(
        a.texture.as_str(),
        "dots" | "confetti" | "circles" | "triangles" | "diamonds"
    ) {
        return Err("Invalid texture shape".into());
    }
    if !a.tolerance.is_finite() || !(0.0..=442.0).contains(&a.tolerance) {
        return Err("Tolerance must be between 0 and 442".into());
    }
    if a.output.is_none() && a.still.is_none() {
        return Err("Specify --output or --still".into());
    }
    if a.output.is_some() && a.still.is_some() {
        return Err("Choose either --output or --still".into());
    }
    if a.output.as_ref() == Some(&a.input) || a.still.as_ref() == Some(&a.input) {
        return Err("Output must differ from input".into());
    }
    if a.still.is_some() && a.frame >= a.fps * a.seconds {
        return Err("Still frame is outside the requested duration".into());
    }
    Ok(())
}

fn parse_key(s: &str) -> Result<[u8; 3]> {
    if s.len() != 6 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("Key must contain six hex digits".into());
    }
    let n = u32::from_str_radix(s, 16)?;
    Ok([(n >> 16) as u8, (n >> 8) as u8, n as u8])
}

fn is_foreground(p: &[u8], video: bool, key: [u8; 3], tolerance: f32) -> bool {
    if p[3] < 128 {
        return false;
    }
    if !video {
        return true;
    }
    let distance: f32 = (0..3).map(|i| (p[i] as f32 - key[i] as f32).powi(2)).sum();
    distance > tolerance * tolerance
}

// SplitMix64 supplies stable, seeded noise independently of platform RNGs.
fn random_cell(mut x: u64, density: u32) -> u8 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    let rank = (x >> 1) & 0xffff;
    let light = if density <= 50 {
        x & 1 != 0 && rank < u64::from(density) * 65536 / 50
    } else {
        x & 1 != 0 || rank < u64::from(density - 50) * 65536 / 50
    };
    if light {
        176
    } else {
        64
    }
}

struct Renderer {
    width: usize,
    height: usize,
    dot: usize,
    columns: usize,
    noise: Vec<u8>,
    direction: Direction,
    period: usize,
    cycles: [u64; 2],
    frames: u32,
    field: Option<particles::Field>,
}

impl Renderer {
    fn new(a: &Args) -> Self {
        // One shared tile. Each layer completes whole passes in the same clip.
        let frames = a.fps * a.seconds;
        let (mut divisor, mut remainder) = (a.speed, a.background_speed);
        while remainder != 0 {
            (divisor, remainder) = (remainder, divisor % remainder);
        }
        let vertical = a.direction.vertical();
        let span = if vertical { a.height } else { a.width };
        let travel = frames * divisor;
        let passes = ((travel + span / 2) / span).max(1);
        let period = ((travel + passes / 2) / passes).max(a.dot_size) as usize;
        let cycles = [a.background_speed, a.speed]
            .map(|speed| u64::from(passes) * u64::from(speed / divisor));
        let (tw, th) = if vertical {
            (a.width as usize, period)
        } else {
            (period, a.height as usize)
        };
        let columns = tw.div_ceil(a.dot_size as usize);
        let rows = th.div_ceil(a.dot_size as usize);
        let noise = (0..if a.texture == "dots" {
            columns * rows
        } else {
            0
        })
            .map(|i| random_cell(a.seed.wrapping_add(i as u64), a.density))
            .collect();
        Self {
            width: a.width as usize,
            height: a.height as usize,
            dot: a.dot_size as usize,
            columns,
            noise,
            direction: a.direction,
            period,
            cycles,
            frames: a.fps * a.seconds,
            field: (a.texture != "dots").then(|| particles::Field::new(a, period)),
        }
    }

    fn layer_shift(&self, frame: u32, layer: usize) -> usize {
        let period = self.period as u64;
        ((u64::from(frame % self.frames) * self.cycles[layer] * period / u64::from(self.frames))
            % period) as usize
    }

    fn shift(&self, frame: u32) -> usize {
        self.layer_shift(frame, 1)
    }

    fn render(&self, mask: &[u8], frame: u32, out: &mut [u8]) {
        assert_eq!(mask.len(), self.width * self.height);
        let shifts = [self.layer_shift(frame, 0), self.shift(frame)]
            .map(|s| (self.direction.sign() * s as i64).rem_euclid(self.period as i64) as usize);
        if let Some(field) = &self.field {
            return field.render(mask, shifts, out);
        }
        assert_eq!(out.len(), mask.len());

        let vertical = self.direction.vertical();
        for y in 0..self.height {
            for x in 0..self.width {
                let i = y * self.width + x;
                let offset = self.period - shifts[usize::from(mask[i] != 0)];
                let (sx, sy) = if vertical {
                    (x, (y + offset) % self.period)
                } else {
                    ((x + offset) % self.period, y)
                };
                let row = (sy / self.dot) * self.columns;
                out[i] = self.noise[row + sx / self.dot];
            }
        }
    }
}

fn image_mask(path: &Path, width: u32, height: u32) -> Result<Vec<u8>> {
    let img = image::open(path)?.into_rgba8();
    let fitted = image::imageops::resize(
        &img,
        ((img.width() as u64 * height as u64 / img.height() as u64).min(width as u64) as u32)
            .max(1),
        ((img.height() as u64 * width as u64 / img.width() as u64).min(height as u64) as u32)
            .max(1),
        FilterType::Triangle,
    );
    let mut canvas = RgbaImage::new(width, height);
    image::imageops::overlay(
        &mut canvas,
        &fitted,
        ((width - fitted.width()) / 2) as i64,
        ((height - fitted.height()) / 2) as i64,
    );
    Ok(canvas.pixels().map(|p| u8::from(p[3] >= 128)).collect())
}

fn video_reader(a: &Args) -> Result<(Child, ChildStdout)> {
    let filter = format!("fps={},scale={}:{}:force_original_aspect_ratio=decrease,format=rgba,pad={}:{}:(ow-iw)/2:(oh-ih)/2:color=black@0", a.fps, a.width, a.height, a.width, a.height);
    let mut child = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&a.input)
        .args([
            "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().ok_or("No decoder stdout")?;
    Ok((child, stdout))
}

fn read_video_frame(reader: &mut ChildStdout, rgba: &mut [u8]) -> Result<bool> {
    let mut first = [0u8; 1];
    if reader.read(&mut first)? == 0 {
        return Ok(false);
    }
    rgba[0] = first[0];
    reader.read_exact(&mut rgba[1..])?;
    Ok(true)
}

pub fn render(a: Args) -> Result<()> {
    validate(&a)?;
    let key = parse_key(&a.key)?;
    eprintln!("Photosensitivity warning: moving high-contrast patterns may cause discomfort or seizures. Preview cautiously and stop if uncomfortable.");
    let n = a.width as usize * a.height as usize;
    let renderer = Renderer::new(&a);
    let mut mask = if a.video {
        vec![0; n]
    } else {
        image_mask(&a.input, a.width, a.height)?
    };
    let mut rgba = if a.video { vec![0; n * 4] } else { Vec::new() };
    let mut decoder = if a.video {
        Some(video_reader(&a)?)
    } else {
        None
    };
    let rgb = renderer.field.is_some();
    let mut frame = vec![0; if rgb { n * 3 } else { n }];
    let scratch = if let Some(path) = &a.output {
        let folder = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        Some(
            tempfile::Builder::new()
                .suffix(".mp4")
                .tempfile_in(folder)?,
        )
    } else {
        None
    };
    let mut encoder = if a.output.is_some() {
        Some(
            Command::new("ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    if rgb { "rgb24" } else { "gray" },
                    "-s",
                    &format!("{}x{}", a.width, a.height),
                    "-r",
                    &a.fps.to_string(),
                    "-i",
                    "pipe:0",
                    "-an",
                    "-c:v",
                    "libx264",
                    "-crf",
                    "12",
                    "-pix_fmt",
                    "yuv420p",
                ])
                .arg(scratch.as_ref().unwrap().path())
                .stdin(Stdio::piped())
                .spawn()?,
        )
    } else {
        None
    };
    let mut written = 0;
    let limit = if a.still.is_some() {
        a.frame + 1
    } else {
        a.fps * a.seconds
    };
    for t in 0..limit {
        if let Some((_, reader)) = decoder.as_mut() {
            if !read_video_frame(reader, &mut rgba)? {
                break;
            }
            for (m, p) in mask.iter_mut().zip(rgba.as_chunks::<4>().0.iter()) {
                *m = u8::from(is_foreground(p, true, key, a.tolerance));
            }
        }
        if a.still.is_some() && t != a.frame {
            continue;
        }
        renderer.render(&mask, t, &mut frame);
        if let Some(path) = &a.still {
            let file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(path)?;
            let img = if rgb {
                image::DynamicImage::ImageRgb8(
                    image::RgbImage::from_raw(a.width, a.height, frame.clone())
                        .ok_or("Invalid frame size")?,
                )
            } else {
                image::DynamicImage::ImageLuma8(
                    image::GrayImage::from_raw(a.width, a.height, frame.clone())
                        .ok_or("Invalid frame size")?,
                )
            };
            img.write_to(&mut std::io::BufWriter::new(file), image::ImageFormat::Png)?;
        } else if let Some(child) = encoder.as_mut() {
            child
                .stdin
                .as_mut()
                .ok_or("No encoder stdin")?
                .write_all(&frame)?;
        }
        written += 1;
    }
    if let Some((mut child, _)) = decoder {
        // The requested duration can end before the source video.
        let _ = child.kill();
        let _ = child.wait();
    }
    if let Some(mut child) = encoder {
        drop(child.stdin.take());
        if !child.wait()?.success() {
            return Err("ffmpeg encoding failed".into());
        }
    }
    if written == 0 {
        return Err("No frames rendered; check source duration and frame index".into());
    }
    if let (Some(path), Some(scratch)) = (&a.output, scratch) {
        if a.video {
            let folder = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let muxed = NamedTempFile::new_in(folder)?;
            audio::mux_source_audio(
                scratch.path(),
                &a.input,
                muxed.path(),
                written as u64,
                a.fps,
            )?;
            muxed.persist_noclobber(path)?;
        } else {
            scratch.persist_noclobber(path)?;
        }
    }
    eprintln!("Rendered {written} frame(s).");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn args() -> Args {
        Args::parse_from([
            "subvisual",
            "--input",
            "test.png",
            "--still",
            "out.png",
            "--width",
            "16",
            "--height",
            "8",
        ])
    }
    #[test]
    fn reproducible_and_sized() {
        let r = Renderer::new(&args());
        let mask = vec![1; 128];
        let mut first = vec![0; 128];
        let mut second = vec![0; 128];
        r.render(&mask, 7, &mut first);
        r.render(&mask, 7, &mut second);
        assert_eq!(first, second);
        assert!(first.iter().all(|v| *v == 64 || *v == 176));
    }
    #[test]
    fn motion_depends_on_mask_after_first_frame() {
        let r = Renderer::new(&args());
        let mut a = vec![0; 128];
        let mut b = vec![0; 128];
        r.render(&[0; 128], 1, &mut a);
        r.render(&[1; 128], 1, &mut b);
        assert_ne!(a, b);
        r.render(&[0; 128], 0, &mut a);
        r.render(&[1; 128], 0, &mut b);
        assert_eq!(a, b);
    }
    #[test]
    fn static_texture_phase_closes_after_clip_duration() {
        let a = args();
        let r = Renderer::new(&a);
        let mask = vec![1; (a.width * a.height) as usize];
        let mut first = vec![0; mask.len()];
        let mut loop_start = vec![0; mask.len()];
        r.render(&mask, 0, &mut first);
        r.render(&mask, a.fps * a.seconds, &mut loop_start);
        assert_eq!(first, loop_start);
        let last = r.shift(a.fps * a.seconds - 1) as i64;
        let wrapped_step = (-(last)).rem_euclid(a.width as i64);
        assert!(wrapped_step <= a.speed as i64 + 1);
    }
    #[test]
    fn alpha_key_and_validation() {
        assert!(!is_foreground(&[255, 0, 0, 0], false, [0, 255, 0], 95.0));
        assert!(is_foreground(&[255, 0, 0, 255], true, [0, 255, 0], 95.0));
        assert!(!is_foreground(&[0, 255, 0, 255], true, [0, 255, 0], 95.0));
        let mut a = args();
        assert!(validate(&a).is_ok());
        a.width = 3;
        assert!(validate(&a).is_err());
        assert!(parse_key("zzzzzz").is_err());
    }
}

#[cfg(test)]
mod diagnostics {
    use super::*;

    #[test]
    fn report_region_statistics() {
        let a = Args::parse_from([
            "subvisual",
            "--input",
            "unused.png",
            "--still",
            "unused-out.png",
            "--width",
            "640",
            "--height",
            "360",
        ]);
        let r = Renderer::new(&a);
        let w = a.width as usize;
        let h = a.height as usize;
        let mask: Vec<u8> = (0..w * h)
            .map(|i| {
                let x = (i % w) as f64 / w as f64 - 0.5;
                let y = (i / w) as f64 / h as f64 - 0.5;
                u8::from(x * x + y * y < 0.09)
            })
            .collect();
        let mut first = vec![0; w * h];
        let mut next = vec![0; w * h];
        r.render(&mask, 0, &mut first);
        r.render(&mask, 1, &mut next);
        for region in 0..=1 {
            let values: Vec<f64> = first
                .iter()
                .zip(&mask)
                .filter(|(_, m)| **m == region)
                .map(|(v, _)| *v as f64)
                .collect();
            let mean = values.iter().sum::<f64>() / values.len() as f64;
            let sd = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len() as f64)
                .sqrt();
            let dx = if region == 1 {
                a.speed as i64
            } else {
                a.background_speed as i64
            };
            let mut matches = 0usize;
            let mut count = 0usize;
            for y in 0..h {
                for x in 0..w {
                    let sx = x + dx as usize;
                    if sx >= w {
                        continue;
                    }
                    let i = y * w + x;
                    let j = y * w + sx;
                    if mask[i] == region && mask[j] == region {
                        count += 1;
                        matches += usize::from(next[i] == first[j]);
                    }
                }
            }
            println!(
                "region {region}: mean {mean:.2}, stddev {sd:.2}, motion-aligned match {:.3}",
                matches as f64 / count as f64
            );
            assert_eq!(matches, count);
        }
    }
}
