use imagia_viewer::{
    cli,
    config::{Antialias, Saved},
};
use zelazo::app::{Key, WindowPlacement};

use crate::support::{CLEAR, CTRL, Desk, RED, chord, pixel, png, press, view};

const fn gray(level: u8) -> [u8; 4] {
    [level, level, level, 255]
}

#[test]
fn the_colours_are_those_of_emulsion_in_both_shades() {
    let desk = Desk::new(&[("clear.png", png(200, 200, CLEAR))]);
    let mut h = desk.open("clear.png");
    assert_eq!(
        [(5, 5), (300, 556), (195, 180), (200, 170)].map(|(x, y)| pixel(&mut h, x, y)),
        [237, 255, 251, 192].map(gray)
    );
    h.click("shade").unwrap();
    h.pointer_leave();
    assert_eq!(
        [(5, 5), (300, 556), (195, 180), (200, 170)].map(|(x, y)| pixel(&mut h, x, y)),
        [49, 80, 93, 70].map(gray)
    );
}

#[test]
fn the_first_start_shows_the_help_with_the_keys_in_effect() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut start = desk.start("bindings = { img_next = [\"N\"] }", Some(desk.path("1.png")));
    start.saved = None;
    let mut h = view(start);
    let keys = h.node_json("help-keys-img_next").unwrap().to_string();
    assert!(keys.contains("\"N\""), "{keys}");
    h.click("toggle-help").unwrap();
    h.rect("help").unwrap_err();
}

#[test]
fn the_state_is_written_when_the_window_closes() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    h.click("shade").unwrap();
    press(&mut h, Key::Char('f'));
    press(&mut h, Key::Char('s'));
    h.set_window_placement(WindowPlacement {
        width: 700,
        height: 500,
        position: None,
        maximized: true,
    });
    h.runtime_mut().close();
    let saved = Saved::read(&desk.path("state/cache.toml")).unwrap().unwrap();
    assert!(saved.window.dark && saved.window.maximized && saved.image.fit_stretches);
    assert_eq!(
        (saved.window.win_w, saved.window.win_h, saved.window.win_x),
        (700, 500, 64)
    );
    assert_eq!(saved.image.antialiasing, Antialias::Always, "large pixels were squares");
}

#[test]
fn the_hint_stays_for_as_long_as_the_secondary_button_is_held() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    h.context_click("area").unwrap();
    h.advance(60_000);
    h.rect("hint").unwrap();
    h.context_release().unwrap();
    h.rect("hint").unwrap_err();
    h.context_click("area").unwrap();
    h.runtime_mut().set_window_focused(false);
    h.rect("hint").unwrap_err();
}

#[test]
fn every_look_of_the_window_is_free_of_diagnostics() {
    let desk = Desk::new(&[("1.png", png(200, 200, CLEAR))]);
    let mut h = desk.open("1.png");
    h.assert_clean();
    h.click("toggle-help").unwrap();
    h.context_click("area").unwrap();
    chord(&mut h, Key::Char('c'), CTRL);
    h.assert_clean();
    h.click("shade").unwrap();
    h.assert_clean();
}

#[test]
fn the_command_line_draws_the_window_with_the_picture_in_it() {
    let desk = Desk::with_pictures(&["1.png"]);
    let out = desk.path("out.png");
    cli::run(["--png".into(), out.clone().into(), desk.path("1.png").into()]).unwrap();
    let drawn = imagia::decode(&std::fs::read(out).unwrap()).unwrap();
    let pixels = drawn.into_rgba8();
    assert!(pixels.as_chunks::<4>().0.contains(&RED));
}
