use super::*;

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
    let render = |seed| {
        let mut texture = texture::Texture::new(128, 96, seed);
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
    let a = render(42);
    assert_eq!(a.len(), 128 * 96 * 3);
    assert_eq!(a, render(42));
    assert_ne!(a, render(41));
}

#[test]
fn opposite_movements_are_tracked_separately() {
    let mut tracker = motion::Motion::new(256, 256);
    let mut mask = vec![0; 256 * 256];
    for t in 0..12 {
        for (y, row) in mask.as_chunks_mut::<256>().0.iter_mut().enumerate() {
            row.fill(0);
            if (24..96).contains(&y) {
                row[80 + t..160 + t].fill(1);
            }
            if (160..232).contains(&y) {
                row[80 - t..160 - t].fill(1);
            }
        }
        tracker.update(&mask);
    }
    assert!(tracker.dx(60.) > 0.7);
    assert!(tracker.dx(196.) < -0.7);
    assert!(tracker.dy(120.).abs() < 0.1);
}
