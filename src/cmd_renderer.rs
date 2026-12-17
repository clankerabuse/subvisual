#[path = "bin/illusion/mask.rs"]
mod mask;
#[path = "bin/illusion/texture.rs"]
mod texture;

use std::{
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
};
use tempfile::NamedTempFile;
pub use texture::Style;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Process(Child);

impl Drop for Process {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn decode(path: &Path) -> Result<Process> {
    let mut command = Command::new("ffmpeg");
    command.args(["-nostdin", "-v", "error", "-xerror"]);
    if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("webm"))
    {
        let probe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-protocol_whitelist",
                "file",
                "-select_streams",
                "V:0",
                "-show_entries",
                "stream=codec_name",
                "-of",
                "csv=p=0",
            ])
            .arg(path)
            .output()
            .map_err(|_| "WebM input requires ffprobe on PATH")?;
        match String::from_utf8_lossy(&probe.stdout).trim() {
            "vp8" => {
                command.args(["-c:v", "libvpx"]);
            }
            "vp9" => {
                command.args(["-c:v", "libvpx-vp9"]);
            }
            _ => {}
        }
    }
    let filters = concat!(
        "setpts=PTS-STARTPTS,fps=60,",
        "scale='max(2,round(iw*if(gt(sar,0),sar,1)/2)*2)':'max(2,round(ih/2)*2)',",
        "setsar=1"
    );
    let child = command
        .args(["-protocol_whitelist", "file", "-i"])
        .arg(path)
        .args(["-map", "0:V:0", "-vf", filters])
        .args([
            "-pix_fmt",
            "rgba",
            "-c:v",
            "pam",
            "-f",
            "image2pipe",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    Ok(Process(child))
}

fn read_header(reader: &mut impl BufRead, line: &mut String) -> Result<Option<(usize, usize)>> {
    let (mut width, mut height) = (0, 0);
    line.clear();
    if reader.read_line(line)? == 0 {
        return Ok(None);
    }
    if line.trim() != "P7" {
        return Err("Invalid FFmpeg frame header".into());
    }
    loop {
        line.clear();
        if reader.read_line(line)? == 0 {
            return Err("Incomplete frame header".into());
        }
        match line.trim().split_once(' ') {
            Some(("WIDTH", value)) => width = value.parse()?,
            Some(("HEIGHT", value)) => height = value.parse()?,
            Some(("DEPTH", "4") | ("MAXVAL", "255") | ("TUPLTYPE", "RGB_ALPHA")) => (),
            _ if line.trim() == "ENDHDR" => break,
            _ => return Err("Expected 8-bit RGBA frames".into()),
        }
    }
    if !(16..=8192).contains(&width)
        || !(16..=8192).contains(&height)
        || width * height > 16_777_216
    {
        return Err(format!("Unsupported dimensions {width}x{height}").into());
    }
    Ok(Some((width, height)))
}

fn encode(path: &Path, width: usize, height: usize) -> Result<Process> {
    let child = Command::new("ffmpeg")
        .args([
            "-nostdin",
            "-v",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &format!("{width}x{height}"),
            "-r",
            "60",
            "-i",
            "pipe:0",
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-an",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-bf",
            "0",
            "-crf",
            "16",
            "-movflags",
            "+faststart",
            "-f",
            "mp4",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()?;
    Ok(Process(child))
}

fn image_mask(path: &Path, width: usize, height: usize) -> Result<Vec<u8>> {
    let source = image::open(path)?.into_rgba8();
    let scale = (width as f64 / source.width() as f64).min(height as f64 / source.height() as f64);
    let w = (source.width() as f64 * scale).round().max(1.) as u32;
    let h = (source.height() as f64 * scale).round().max(1.) as u32;
    let resized = image::imageops::resize(&source, w, h, image::imageops::FilterType::Lanczos3);
    // Detect the background before letterboxing, just as for video.
    let mut inner = vec![0; (w * h) as usize];
    mask::Matte::default().extract(&resized, w as usize, &mut inner);
    let mut full = vec![0; width * height];
    let left = (width - w as usize) / 2;
    let top = (height - h as usize) / 2;
    for (y, row) in inner.chunks_exact(w as usize).enumerate() {
        let start = (top + y) * width + left;
        full[start..start + row.len()].copy_from_slice(row);
    }
    Ok(full)
}

/// Render the original confetti effect.
pub fn render_cmd(input: &Path, output: &Path, video: bool, seconds: u32) -> Result<()> {
    render_cmd_with_style(input, output, video, seconds, Style::default())
}

/// Static PNG masks repeat for the requested duration; video masks run to EOF.
pub fn render_cmd_with_style(
    input: &Path,
    output: &Path,
    video: bool,
    seconds: u32,
    style: Style,
) -> Result<()> {
    if !input.is_file() {
        return Err(format!("Cannot find input {}", input.display()).into());
    }
    if output.exists() {
        return Err("Output already exists".into());
    }

    let (width, height, mut decoder, mut reader) = if video {
        let mut decoder = decode(input)?;
        let mut reader = BufReader::new(decoder.0.stdout.take().ok_or("No decoder output")?);
        let mut line = String::new();
        let size = read_header(&mut reader, &mut line)?.ok_or("No video frames decoded")?;
        (size.0, size.1, Some(decoder), Some((reader, line)))
    } else {
        (1280, 720, None, None)
    };

    let mut texture = texture::Texture::new(width, height, 42, style);
    let mut matte = mask::Matte::default();
    let mut mask = vec![0; width * height];
    let mut rgba = if video {
        vec![0; width * height * 4]
    } else {
        Vec::new()
    };
    if !video {
        mask = image_mask(input, width, height)?;
    }
    let mut rgb = vec![0; width * height * 3];
    let folder = output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let scratch = NamedTempFile::new_in(folder)?;
    let mut encoder = encode(scratch.path(), width, height)?;
    let mut frames = 0u64;
    let mut found_shape = !video && mask.contains(&1) && mask.contains(&0);
    let frame_limit = if video {
        u64::MAX
    } else {
        u64::from(seconds) * 60
    };

    loop {
        if frames >= frame_limit {
            break;
        }
        if let Some((reader, _)) = reader.as_mut() {
            if reader.read_exact(&mut rgba).is_err() {
                break;
            }
            found_shape |= matte.extract(&rgba, width, &mut mask);
        }
        texture.render(&mask, &mut rgb);
        encoder
            .0
            .stdin
            .as_mut()
            .ok_or("No encoder input")?
            .write_all(&rgb)?;
        frames += 1;
        if let Some((reader, header_line)) = reader.as_mut() {
            match read_header(reader, header_line)? {
                None => break,
                Some(size) if size == (width, height) => (),
                _ => return Err("Input changed resolution mid-video".into()),
            }
        }
    }

    if let Some(mut decoder) = decoder.take() {
        if !decoder.0.wait()?.success() {
            return Err("FFmpeg could not finish decoding the input".into());
        }
    }
    if !found_shape {
        return Err(
            "No silhouette found. Use a contrasting solid background or transparency.".into(),
        );
    }
    if frames < 2 {
        return Err("Need at least two frames to show motion".into());
    }
    drop(encoder.0.stdin.take());
    if !encoder.0.wait()?.success() {
        return Err("MP4 encoding failed. Check FFmpeg libx264 support.".into());
    }
    if video {
        let muxed = NamedTempFile::new_in(folder)?;
        crate::audio::mux_source_audio(scratch.path(), input, muxed.path(), frames, 60)?;
        std::fs::copy(muxed.path(), output)?;
    } else {
        std::fs::copy(scratch.path(), output)?;
    }
    Ok(())
}
