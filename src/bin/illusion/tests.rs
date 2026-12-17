use super::*;
use clap::ValueEnum;
use texture::{Style, Texture};

#[test]
fn matte_uses_alpha_or_border_and_keeps_its_polarity() {
    for (bg, fg) in [
        ([0, 0, 0, 255], [255, 255, 255, 255]),
        ([254, 253, 255, 255], [1, 2, 1, 255]),
        ([0, 255, 0, 255], [210, 30, 15, 255]),
        ([0, 0, 0, 0], [0, 0, 0, 255]),
    ] {
        let mut matte = mask::Matte::default();
        let mut frame = [bg; 25];
        let mut mask = [1; 25];
        assert!(!matte.extract(frame.as_flattened(), 5, &mut mask));
        assert_eq!(mask, [0; 25]);
        frame[12] = fg;
        assert!(matte.extract(frame.as_flattened(), 5, &mut mask));
        assert_eq!(mask.iter().sum::<u8>(), 1);
        assert_eq!(mask[12], 1);
        frame.fill(fg);
        frame[12] = bg;
        assert!(matte.extract(frame.as_flattened(), 5, &mut mask));
        assert_eq!(mask.iter().sum::<u8>(), 24);
    }
}

#[test]
fn malformed_or_oversized_frames_fail() {
    for bytes in [
        "P7\nWIDTH 1920\n",
        "P7\nWIDTH 8192\nHEIGHT 8192\nENDHDR\n",
        "P7\nDEPTH 3\nENDHDR\n",
    ] {
        assert!(header(&mut bytes.as_bytes(), &mut String::new()).is_err());
    }
}

#[test]
fn moving_texture_is_seeded_and_sized() {
    let render = |seed, style| {
        let mut texture = Texture::new(128, 96, seed, style);
        let mut frame = vec![0; 128 * 96 * 3];
        let mut mask = vec![0; 128 * 96];
        for t in 0..6 {
            for row in &mut mask.as_chunks_mut::<128>().0[24..72] {
                row.fill(0);
                row[30 + t..90 + t].fill(1);
            }
            texture.render(&mask, &mut frame);
        }
        frame
    };
    let mut results = std::collections::HashSet::new();
    for &style in Style::value_variants() {
        let a = render(42, style);
        assert_eq!(a.len(), 128 * 96 * 3);
        assert!(a == render(42, style));
        assert!(a != render(41, style));
        assert!(results.insert(a), "{style:?} duplicated another style");
    }
}

#[test]
fn style_defaults_to_confetti_and_rejects_unknown_names() {
    let args = Args::try_parse_from(["illusion", "mask.mp4"]).unwrap();
    assert_eq!(args.style, Style::Confetti);
    assert!(Args::try_parse_from(["illusion", "mask.mp4", "--style", "unknown"]).is_err());
}

#[test]
fn changing_masks_never_distort_or_freeze_the_field() {
    for &style in Style::value_variants() {
        check_mask_changes(style);
    }
}

fn check_mask_changes(style: Style) {
    let mut a = Texture::new(192, 128, 42, style);
    let mut b = Texture::new(192, 128, 42, style);
    let mut mask = vec![0; 192 * 128];
    let mut x = vec![0; mask.len() * 3];
    let mut y = x.clone();
    for frame in 0..48 {
        for row in mask.as_chunks_mut::<192>().0 {
            row.fill(0);
            row[50 - frame..140 + frame].fill(1);
        }
        a.render(&mask, &mut x);
        mask.fill(0);
        b.render(&mask, &mut y);
    }
    for layer in [1, 0] {
        mask.fill(layer);
        a.render(&mask, &mut x);
        b.render(&mask, &mut y);
        assert!(x == y);
        a.render(&mask, &mut x);
        assert!(x != y);
        b.render(&mask, &mut y);
    }
}

#[test]
fn audio_options() {
    let parse = |flags: &[&str]| {
        Args::try_parse_from(
            ["illusion", "mask.mp4"]
                .into_iter()
                .chain(flags.iter().copied()),
        )
    };
    let defaults = parse(&[]).unwrap();
    assert!(!defaults.keep_audio && defaults.audio_from.is_none());
    assert!(parse(&["--audio-from"]).is_err());
    assert_eq!(
        parse(&["--keep-audio", "--audio-from", "original.mov"])
            .err()
            .unwrap()
            .kind(),
        clap::error::ErrorKind::ArgumentConflict
    );
}
