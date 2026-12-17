mod mask;
#[cfg(test)]
mod tests;
mod texture;

use clap::Parser;
use std::{
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
};
use subvisual::AudioSource;
use tempfile::NamedTempFile;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Turn a silhouette video into a motion illusion. Moving patterns may
/// trigger photosensitivity. The output never plays automatically.
#[derive(Parser)]
struct Args {
    /// Local video with transparency or a silhouette against a solid color
    input: PathBuf,
    /// New MP4 file (defaults to <input>-illusion.mp4)
    output: Option<PathBuf>,
    /// Motion and appearance of the particles
    #[arg(long, value_enum, default_value_t)]
    style: texture::Style,
    /// Keep the input video's audio if present
    #[arg(long, conflicts_with = "audio_from")]
    keep_audio: bool,
    /// Replace the soundtrack with audio from original footage
    #[arg(long, value_name = "FILE")]
    audio_from: Option<PathBuf>,
}

struct Ffmpeg(Child);

impl Drop for Ffmpeg {
    fn drop(&mut self) {
        // Early return (e.g. disk full) must also stop the other end of the pipe.
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn ffmpeg() -> Command {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error", "-xerror"]);
    cmd
}

fn decode(path: &Path) -> Result<Ffmpeg> {
    let mut cmd = ffmpeg();
    // FFmpeg's native VP8/VP9 decoders discard the WebM alpha plane.
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("webm"))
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
                cmd.args(["-c:v", "libvpx"]);
            }
            "vp9" => {
                cmd.args(["-c:v", "libvpx-vp9"]);
            }
            _ => {}
        }
    }
    // PAM carries the actual dimensions after autorotation and correction
    // for non-square pixels. The fps filter resamples by presentation time.
    let filters = concat!(
        "setpts=PTS-STARTPTS,fps=60,",
        "scale='max(2,round(iw*if(gt(sar,0),sar,1)/2)*2)':'max(2,round(ih/2)*2)',",
        "setsar=1"
    );
    let child = cmd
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
        .spawn()
        .map_err(|e| format!("Cannot start ffmpeg. Check PATH. {e}"))?;
    Ok(Ffmpeg(child))
}

fn header(reader: &mut impl BufRead, line: &mut String) -> Result<Option<(usize, usize)>> {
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
            Some(("WIDTH", v)) => width = v.parse()?,
            Some(("HEIGHT", v)) => height = v.parse()?,
            Some(("DEPTH", "4") | ("MAXVAL", "255") | ("TUPLTYPE", "RGB_ALPHA")) => (),
            _ if line.trim() == "ENDHDR" => break,
            _ => return Err("Expected 8-bit RGBA frames".into()),
        }
    }
    if !(16..=8192).contains(&width)
        || !(16..=8192).contains(&height)
        || width * height > 16_777_216
    {
        return Err(format!("Unsupported dimensions {width}x{height}. Use 16–8192 pixels per side and at most 16 megapixels.").into());
    }
    Ok(Some((width, height)))
}

fn encode(path: &Path, w: usize, h: usize) -> Result<Ffmpeg> {
    let child = ffmpeg()
        .args([
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &format!("{w}x{h}"),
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
    Ok(Ffmpeg(child))
}

fn run(args: Args) -> Result<()> {
    if !args.input.is_file() {
        return Err(format!("Cannot find input video {}", args.input.display()).into());
    }
    let output = args.output.unwrap_or_else(|| {
        let mut name = args.input.file_stem().unwrap().to_owned();
        name.push("-illusion.mp4");
        args.input.with_file_name(name)
    });
    if !output
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
    {
        return Err("Choose an output filename ending in .mp4".into());
    }
    if output.try_exists()? {
        return Err(format!(
            "{} already exists. Choose a new output name.",
            output.display()
        )
        .into());
    }
    eprintln!("Photosensitivity warning: moving patterns can cause discomfort or seizures. Stop playback if uncomfortable.");
    let input = std::path::absolute(&args.input)?;
    let output = std::path::absolute(output)?;
    let audio = if let Some(path) = args.audio_from {
        Some(
            AudioSource::probe(&path)?
                .ok_or_else(|| format!("No audio stream in {}", path.display()))?,
        )
    } else if args.keep_audio {
        AudioSource::probe(&input)?
    } else {
        None
    };
    let folder = output.parent().ok_or("Missing output folder")?;
    let file = NamedTempFile::new_in(folder)?;
    let mut decoder = decode(&input)?;
    let mut reader = BufReader::new(decoder.0.stdout.take().unwrap());
    let mut line = String::new();
    let (w, h) = header(&mut reader, &mut line)?
        .ok_or("No video frames decoded. Check the file and FFmpeg codecs.")?;
    eprintln!("Rendering {w}×{h} at 60 fps");
    let mut encoder = encode(file.path(), w, h)?;
    let mut rgba = vec![0; w * h * 4];
    let mut mask = vec![0; w * h];
    let mut rgb = vec![0; w * h * 3];
    let mut matte = mask::Matte::default();
    let mut texture = texture::Texture::new(w, h, 42, args.style);
    let mut frames = 0u64;
    let mut found_shape = false;
    loop {
        reader.read_exact(&mut rgba)?;
        found_shape |= matte.extract(&rgba, w, &mut mask);
        texture.render(&mask, &mut rgb);
        encoder.0.stdin.as_mut().unwrap().write_all(&rgb)?;
        frames += 1;
        if frames.is_multiple_of(60) {
            eprint!("\rRendered {} seconds", frames / 60);
        }
        match header(&mut reader, &mut line)? {
            None => break,
            Some(size) if size == (w, h) => (),
            _ => return Err("Input changed resolution mid-video".into()),
        }
    }
    eprintln!();
    if !decoder.0.wait()?.success() {
        return Err("FFmpeg could not finish decoding the input".into());
    }
    if !found_shape {
        return Err(
            "No silhouette found. Use a contrasting solid background or transparency.".into(),
        );
    }
    if frames < 2 {
        return Err("Need at least two frames to show motion".into());
    }
    if !encoder.0.wait()?.success() {
        return Err("MP4 encoding failed. Check disk space and FFmpeg libx264 support.".into());
    }
    let finished = if let Some(source) = audio {
        let muxed = NamedTempFile::new_in(folder)?;
        source.mux(file.path(), muxed.path(), frames, 60)?;
        muxed
    } else {
        file
    };
    finished.persist_noclobber(&output)?;
    eprintln!("Saved {} frames to {}", frames, output.display());
    Ok(())
}

fn main() {
    if let Err(e) = run(Args::parse()) {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}
