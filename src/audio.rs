use std::path::Path;
use std::process::Command;

/// Mux source audio onto a rendered silent video, bounded to the rendered
/// duration and aligned to the beginning of the clip.
pub(crate) fn mux_source_audio(
    rendered_video: &Path,
    source_video: &Path,
    output: &Path,
    frames: u64,
    fps: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    let duration = frames as f64 / f64::from(fps);
    let result = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(rendered_video)
        .arg("-i")
        .arg(source_video)
        .args([
            "-map",
            "0:v:0",
            "-map",
            "1:a?",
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
