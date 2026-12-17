use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

const W: usize = 384;
const H: usize = 256;
const N: usize = W * H;

fn make_clip(path: &Path, blank: bool) {
    let mut child = Command::new("ffmpeg")
        .args([
            "-v", "error", "-f", "rawvideo", "-pix_fmt", "gray", "-s", "384x256", "-r", "30", "-i",
            "pipe:0", "-c:v", "ffv1",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    for t in 0..15 {
        let mut frame = vec![0; N];
        if !blank {
            for row in &mut frame.as_chunks_mut::<W>().0[44..212] {
                row[80 + 2 * t..248 + 2 * t].fill(255);
            }
        }
        child.stdin.as_mut().unwrap().write_all(&frame).unwrap();
    }
    assert!(child.wait().unwrap().success());
}

#[derive(Default)]
struct Region {
    n: f64,
    sum: f64,
    squares: f64,
    aligned: f64,
    other: f64,
}

impl Region {
    fn mean(&self) -> f64 {
        self.sum / self.n
    }
    fn contrast(&self) -> f64 {
        (self.squares / self.n - self.mean().powi(2)).sqrt()
    }
    fn correlation(&self, product: f64) -> f64 {
        (product / self.n - self.mean().powi(2)) / self.contrast().powi(2)
    }
}

#[test]
#[ignore = "requires FFmpeg with FFV1 and libx264, plus ffprobe"]
fn exported_motion_and_concealment() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("moving mask.mkv");
    let output = dir.path().join("moving mask-illusion.mp4");
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_illusion"))
            .arg(&input)
            .output()
            .unwrap()
    };
    make_clip(&input, false);
    let result = run();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );

    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height,r_frame_rate",
            "-of",
            "csv=p=0",
        ])
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&probe.stdout).trim(),
        "h264,384,256,60/1"
    );
    check_motion(&output, "confetti");
    for style in ["bubbles", "starfield", "pixel-rain", "fireflies"] {
        let styled = dir.path().join(format!("{style}.mp4"));
        let result = Command::new(env!("CARGO_BIN_EXE_illusion"))
            .args(["--style", style])
            .arg(&input)
            .arg(&styled)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        check_motion(&styled, style);
    }

    let original = std::fs::read(&output).unwrap();
    assert!(!run().status.success());
    assert_eq!(original, std::fs::read(&output).unwrap());

    let blank = dir.path().join("blank.mkv");
    make_clip(&blank, true);
    let failed = Command::new(env!("CARGO_BIN_EXE_illusion"))
        .arg(&blank)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("No silhouette"));
    assert!(!dir.path().join("blank-illusion.mp4").exists());
}

fn check_motion(output: &Path, style: &str) {
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(output)
        .args(["-pix_fmt", "gray", "-f", "rawvideo", "pipe:1"])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    assert_eq!(decoded.stdout.len(), 30 * N);
    let frames = decoded.stdout.as_chunks::<N>().0;
    let mut regions = [Region::default(), Region::default()];
    for t in 6..28 {
        let left = 80 + 2 * (t / 2);
        // At this resolution the two fields each move two pixels per frame.
        let (dx, dy) = match style {
            "confetti" => (4, 0),
            "bubbles" => (0, -4),
            "starfield" => (4, -2),
            "pixel-rain" => (0, 4),
            "fireflies" => {
                let step = std::f64::consts::TAU / 120.;
                let orbit = |t: usize| {
                    let a = t as f64 * step;
                    (
                        (2. * a.sin() / step).round() as isize,
                        (2. * (1. - a.cos()) / step).round() as isize,
                    )
                };
                let (x, y) = orbit(t);
                let (nx, ny) = orbit(t + 2);
                (nx - x, ny - y)
            }
            _ => unreachable!(),
        };
        let shift = dy * W as isize + dx;
        for y in 8..H - 8 {
            for x in 8..W - 8 {
                // Compare pairs two frames apart. Stay clear of the edge
                // where particles legitimately extend into the other region.
                let subject = (left + 8..left + 160).contains(&x) && (52..204).contains(&y);
                if !subject && (left - 8..left + 176).contains(&x) && (36..220).contains(&y) {
                    continue;
                }
                let i = y * W + x;
                let delta = if subject { shift } else { -shift };
                let same = i.wrapping_add_signed(delta);
                let other = i.wrapping_add_signed(-delta);
                let v = f64::from(frames[t][i]);
                let r = &mut regions[usize::from(subject)];
                r.n += 1.;
                r.sum += v;
                r.squares += v * v;
                r.aligned += v * f64::from(frames[t + 2][same]);
                r.other += v * f64::from(frames[t + 2][other]);
            }
        }
    }
    for (i, r) in regions.iter().enumerate() {
        println!(
            "{style} region {i} mean {:.2}, contrast {:.2}, aligned correlation {:.3}, opposite {:.3}",
            r.mean(),
            r.contrast(),
            r.correlation(r.aligned),
            r.correlation(r.other)
        );
        assert!(r.correlation(r.aligned) > 0.65);
        assert!(r.correlation(r.other).abs() < 0.2);
    }
    assert!((regions[0].mean() - regions[1].mean()).abs() < 4.);
    assert!((regions[0].contrast() - regions[1].contrast()).abs() < 4.);
}

fn convert(input: &Path, output: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_illusion"));
    cmd.arg(input).arg(output);
    cmd
}

fn checked(cmd: &mut Command) -> Vec<u8> {
    let result = cmd.output().unwrap();
    assert!(
        result.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    result.stdout
}

fn streams(path: &Path) -> Vec<String> {
    String::from_utf8(checked(
        Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_name,nb_frames",
                "-of",
                "csv=p=0",
            ])
            .arg(path),
    ))
    .unwrap()
    .lines()
    .map(str::to_owned)
    .collect()
}

fn samples(path: &Path) -> Vec<i16> {
    checked(
        Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-ac", "1", "-ar", "48000", "-f", "s16le", "pipe:1"]),
    )
    .as_chunks::<2>()
    .0
    .iter()
    .map(|&b| i16::from_le_bytes(b))
    .collect()
}

// Count positive zero crossings in a 100 ms window to identify the soundtrack.
fn check_tone(window: &[i16], hz: usize) {
    assert_eq!(window.len(), 4800);
    let cycles = window.windows(2).filter(|s| s[0] <= 0 && s[1] > 0).count();
    assert!(cycles.abs_diff(hz / 10) <= 2, "{cycles} cycles for {hz} Hz");
}

#[test]
#[ignore = "requires FFmpeg with lavfi, FFV1, libx264 and AAC, plus ffprobe"]
fn soundtrack_timing_and_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let path = |name| dir.path().join(name);
    let mask = path("mask.mkv");
    make_clip(&mask, false);
    let input = path("input.mkv");
    let original = path("original footage.mkv");
    // A long tone begins 150 ms after the first video frame.
    checked(
        Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(&mask)
            .args([
                "-itsoffset",
                "0.15",
                "-f",
                "lavfi",
                "-i",
                "sine=440:r=48000:d=1",
                "-c:v",
                "copy",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&input),
    );
    // The first 200 ms of audio precede the video. Removing that silence
    // should leave a 200 ms tone at the very beginning of the render.
    checked(
        Command::new("ffmpeg")
            .args(["-v", "error", "-itsoffset", "0.2", "-i"])
            .arg(&mask)
            .args([
                "-f",
                "lavfi",
                "-i",
                "sine=880:r=48000:d=0.2,adelay=200",
                "-c:v",
                "copy",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&original),
    );
    let silent = path("silent.mp4");
    checked(&mut convert(&input, &silent));
    assert_eq!(streams(&silent), ["h264,30"]);
    let fallback = path("fallback.mp4");
    checked(convert(&mask, &fallback).arg("--keep-audio"));
    assert_eq!(streams(&fallback), ["h264,30"]);

    let kept = path("kept.mp4");
    checked(convert(&input, &kept).arg("--keep-audio"));
    let replaced = path("replaced.mp4");
    checked(
        convert(&input, &replaced)
            .arg("--audio-from")
            .arg(&original),
    );
    let video = |file: &Path| {
        checked(
            Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(file)
                .args(["-an", "-c:v", "copy", "-f", "h264", "pipe:1"]),
        )
    };
    let expected = video(&silent);
    for file in [&kept, &replaced] {
        let info = streams(file);
        assert_eq!(info.len(), 2);
        assert_eq!(info[0], "h264,30");
        assert!(info[1].starts_with("aac,"));
        assert!(
            video(file) == expected,
            "H.264 stream changed during muxing"
        );
    }
    let late = samples(&kept);
    assert!(late.len().abs_diff(24000) < 1024);
    assert!(late[..6000].iter().all(|v| v.unsigned_abs() < 100));
    check_tone(&late[8000..12800], 440);
    let early = samples(&replaced);
    assert!(early.len().abs_diff(9600) < 1024);
    check_tone(&early[480..5280], 880);
}

#[test]
#[ignore = "requires FFmpeg with lavfi, FFV1, libx264 and AAC, plus ffprobe"]
fn audio_failures_leave_no_files() {
    let dir = tempfile::tempdir().unwrap();
    let mask = dir.path().join("silent.mkv");
    make_clip(&mask, false);
    let output = dir.path().join("output.mp4");
    for (source, message) in [
        (dir.path().join("missing.mov"), "Cannot find audio source"),
        (mask.clone(), "No audio stream"),
    ] {
        let failed = convert(&mask, &output)
            .arg("--audio-from")
            .arg(source)
            .output()
            .unwrap();
        assert!(!failed.status.success());
        assert!(String::from_utf8_lossy(&failed.stderr).contains(message));
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }
    // A WAV with an unknown codec still probes as audio but fails during muxing.
    let broken = dir.path().join("broken.wav");
    checked(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "sine=d=0.1",
                "-c:a",
                "pcm_s16le",
            ])
            .arg(&broken),
    );
    let mut wav = std::fs::read(&broken).unwrap();
    assert_eq!(&wav[12..16], b"fmt ");
    wav[20..22].copy_from_slice(&0xdead_u16.to_le_bytes());
    std::fs::write(&broken, wav).unwrap();
    let failed = convert(&mask, &output)
        .arg("--audio-from")
        .arg(&broken)
        .output()
        .unwrap();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("Could not preserve source audio"));
    assert!(!output.exists());
    assert_eq!(dir.path().read_dir().unwrap().count(), 2);

    std::fs::write(&output, b"existing").unwrap();
    assert!(!convert(&mask, &output)
        .arg("--keep-audio")
        .output()
        .unwrap()
        .status
        .success());
    assert_eq!(std::fs::read(output).unwrap(), b"existing");
}
