use imagia::{ColorType, Frame, Image};
use zelazo::app::Key;

use crate::support::{ALT, Desk, RED, chord, corpus, pixel, png, press, shown_name, view};

#[test]
fn a_presentation_goes_on_every_six_seconds_until_it_is_stopped() {
    let desk = Desk::with_pictures(&["1.png", "2.png", "3.png"]);
    let mut h = desk.open("1.png");
    press(&mut h, Key::Char('p'));
    assert_eq!(h.app().title(), "1.png : Presenting : I M A G I A");
    h.advance(5900);
    assert_eq!(shown_name(&h), "1.png");
    h.advance(200);
    assert_eq!(shown_name(&h), "2.png");
    press(&mut h, Key::Char('p'));
    h.advance(20_000);
    assert_eq!(shown_name(&h), "2.png");
}

#[test]
fn a_shuffled_presentation_shows_every_picture() {
    let names = ["1.png", "2.png", "3.png", "4.png"];
    let desk = Desk::with_pictures(&names);
    let mut h = desk.open("1.png");
    chord(&mut h, Key::Char('p'), ALT);
    let mut seen: Vec<_> = (0..4)
        .map(|_| {
            h.advance(6000);
            h.settle();
            shown_name(&h)
        })
        .collect();
    seen.sort_unstable();
    assert_eq!(seen, names);
}

#[test]
fn the_folder_plays_as_a_film_and_passes_over_broken_files() {
    let desk = Desk::with_pictures(&["1.png", "3.png"]);
    desk.write("2.png", b"broken");
    let mut h = desk.open("1.png");
    chord(&mut h, Key::Char('a'), ALT);
    let mut seen = Vec::new();
    for _ in 0..3 {
        h.advance(40);
        h.settle();
        seen.push(shown_name(&h));
    }
    assert_eq!(seen, ["failed 2.png", "3.png", "1.png"]);
}

#[test]
fn an_animation_plays_by_itself_and_a_still_picture_does_not() {
    let animated = corpus("gif/src00-64x48-gifsicle-animated-delay.gif");
    let desk = Desk::new(&[("1.gif", animated), ("2.png", png(10, 10, RED))]);
    let mut h = desk.open("1.gif");
    let mut looks = std::collections::BTreeSet::new();
    for _ in 0..100 {
        looks.insert(source(&mut h));
        h.advance(50);
    }
    assert!(looks.len() > 1, "{looks:?}");
    press(&mut h, Key::Right);
    let still = source(&mut h);
    h.advance(5000);
    assert_eq!(source(&mut h), still);
}

fn source(h: &mut zelazo::test::Harness<imagia_viewer::app::Viewer>) -> String {
    h.node_json("tile-0").unwrap().to_string()
}

const SIDE: u32 = 32;
const LONG: u8 = 20;
const KEPT: u8 = 4;
/// The kept frames, the shown one, those ahead of it, the neighbour and two checkerboards.
const MOST_IN_STORE: usize = 10;
const DELAY_MS: u32 = 50;

fn shade(frame: u8) -> [u8; 4] {
    [frame * 10, 100, 0, 255]
}

/// Twenty frames in a memory where only `KEPT` may be kept.
fn long_animation() -> (Desk, zelazo::test::Harness<imagia_viewer::app::Viewer>) {
    let frames: Vec<_> = (0..LONG)
        .map(|number| {
            let pixels = shade(number).repeat((SIDE * SIDE) as usize);
            let image = Image::from_u8(SIDE, SIDE, ColorType::Rgba, pixels).unwrap();
            Frame {
                image,
                delay_ms: DELAY_MS,
            }
        })
        .collect();
    let bytes = imagia::encode_frames(&frames, imagia::Encode::Png, 0).unwrap();
    let desk = Desk::new(&[("1.png", bytes), ("2.png", png(10, 10, RED))]);
    let mut start = desk.start("", Some(desk.path("1.png")));
    start.capacity = u64::from(SIDE * SIDE * 4) * 16;
    (desk, view(start))
}

#[test]
fn an_animation_too_long_to_be_kept_plays_to_its_end_and_again() {
    let (_desk, mut h) = long_animation();
    for number in (0..LONG).chain(0..LONG).chain(0..3) {
        assert_eq!(pixel(&mut h, 290, 263), shade(number), "frame {number}");
        let stored = h.app().pictures_in_store();
        assert!(stored <= MOST_IN_STORE, "{stored} at frame {number}");
        h.advance(DELAY_MS.into());
        h.settle();
    }
    press(&mut h, Key::Right);
    press(&mut h, Key::Left);
    assert_eq!(pixel(&mut h, 290, 263), shade(0), "from its beginning");
}

#[test]
fn a_long_animation_whose_file_is_gone_goes_on_with_the_frames_that_are_kept() {
    let (desk, mut h) = long_animation();
    std::fs::remove_file(desk.path("1.png")).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..30 {
        seen.insert(pixel(&mut h, 290, 263));
        h.advance(DELAY_MS.into());
        h.settle();
    }
    assert_eq!(seen, (0..KEPT).map(shade).collect());
}
