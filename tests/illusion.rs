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
    let decoded = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(&output)
        .args(["-pix_fmt", "gray", "-f", "rawvideo", "pipe:1"])
        .output()
        .unwrap();
    assert!(decoded.status.success());
    assert_eq!(decoded.stdout.len(), 30 * N);
    let frames = decoded.stdout.as_chunks::<N>().0;
    let mut regions = [Region::default(), Region::default()];
    for t in 6..28 {
        let left = 80 + 2 * (t / 2);
        for y in 8..H - 8 {
            for x in 8..W - 8 {
                // Compare pairs two frames apart. Stay clear of the edge
                // where strips legitimately extend into the other region.
                let subject = (left + 8..left + 160).contains(&x) && (52..204).contains(&y);
                if !subject && (left - 8..left + 176).contains(&x) && (36..220).contains(&y) {
                    continue;
                }
                let i = y * W + x;
                let (same, other) = if subject {
                    (i + 2, i - 4)
                } else {
                    (i - 4, i + 2)
                };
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
            "region {i} mean {:.2}, contrast {:.2}, aligned correlation {:.3}, opposite {:.3}",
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
