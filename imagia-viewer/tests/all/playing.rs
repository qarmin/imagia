use zelazo::app::Key;

use crate::support::{ALT, Desk, RED, chord, corpus, png, press, shown_name};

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
