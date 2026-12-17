use std::path::{Path, PathBuf};
use std::process::Command;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct AudioSource {
    path: PathBuf,
    origin: f64,
}

fn stream_start(path: &Path, selector: &str) -> Result<Option<f64>> {
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            selector,
            "-show_entries",
            "stream=start_time",
            "-of",
            "default=nw=1:nk=1",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("Cannot start ffprobe. Check PATH. {e}"))?;
    if !probe.status.success() {
        return Err(format!(
            "Cannot inspect {}: {}",
            path.display(),
            String::from_utf8_lossy(&probe.stderr).trim()
        )
        .into());
    }
    match std::str::from_utf8(&probe.stdout)?.trim() {
        "" => Ok(None),
        "N/A" => Ok(Some(0.0)),
        time => Ok(Some(time.parse()?)),
    }
}

impl AudioSource {
    /// Align to the source's first video frame, or the first audio sample for audio-only files.
    pub fn probe(path: &Path) -> Result<Option<Self>> {
        if !path.is_file() {
            return Err(format!("Cannot find audio source {}", path.display()).into());
        }
        let path = std::path::absolute(path)?;
        let Some(audio_start) = stream_start(&path, "a:0")? else {
            return Ok(None);
        };
        let origin = stream_start(&path, "V:0")?.unwrap_or(audio_start);
        Ok(Some(Self { path, origin }))
    }

    pub fn mux(&self, rendered_video: &Path, output: &Path, frames: u64, fps: u32) -> Result<()> {
        mux(
            rendered_video,
            &self.path,
            output,
            frames,
            fps,
            Some(self.origin),
        )
    }
}

/// Mux source audio onto a rendered silent video, bounded to the rendered
/// duration and aligned to the beginning of the clip.
pub(crate) fn mux_source_audio(
    rendered_video: &Path,
    source_video: &Path,
    output: &Path,
    frames: u64,
    fps: u32,
) -> Result<()> {
    mux(rendered_video, source_video, output, frames, fps, None)
}

fn mux(
    rendered_video: &Path,
    source_video: &Path,
    output: &Path,
    frames: u64,
    fps: u32,
    origin: Option<f64>,
) -> Result<()> {
    let duration = frames as f64 / f64::from(fps);
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(rendered_video);
    // The converter resets video PTS to zero. Keep absolute audio PTS and
    // subtract the same origin so first_pts trims early samples or pads late ones.
    let mapping = if let Some(start) = origin {
        cmd.args([
            "-xerror",
            "-copyts",
            "-protocol_whitelist",
            "file",
            "-itsoffset",
        ])
        .arg(format!("{:.6}", -start));
        "1:a:0"
    } else {
        "1:a?"
    };
    let result = cmd
        .arg("-i")
        .arg(source_video)
        .args([
            "-map",
            "0:v:0",
            "-map",
            mapping,
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-af",
            "aresample=async=1:first_pts=0",
            "-t",
        ])
        .arg(format!("{duration:.6}"))
        .args(["-movflags", "+faststart", "-f", "mp4"])
        .arg(output)
        .output()?;
    if !result.status.success() {
        return Err(format!(
            "Could not preserve source audio: {}",
            String::from_utf8_lossy(&result.stderr).trim()
        )
        .into());
    }
    Ok(())
}
