use imagia_viewer::{app::Msg, camera::Scaling};
use zelazo::{
    app::{Key, Modifiers, WindowRequest},
    test::Selector,
};

use crate::support::{Desk, RED, png, press};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn the_buttons_and_keys_choose_how_the_picture_fits() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    assert_eq!(
        (h.app().camera().scaling(), h.app().camera().zoom()),
        (Scaling::FitBest, 1.0)
    );
    h.click("fit-stretch").unwrap();
    assert!(close(h.app().camera().zoom(), 5.8));
    press(&mut h, Key::Char('q'));
    assert!(h.app().camera().is_original_size());
    press(&mut h, Key::Char('f'));
    assert_eq!(h.app().camera().scaling(), Scaling::FitStretch);
    press(&mut h, Key::Char('e'));
    assert_eq!(h.app().camera().scaling(), Scaling::FitBest);
}

#[test]
fn a_pinch_zooms_and_a_drag_moves_the_picture() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    h.pinch(Selector::Point(290.0, 263.0), 2.0).unwrap();
    assert!(close(h.app().camera().zoom(), 2.0));
    let before = h.app().camera().placement().unwrap();
    h.press_down(Selector::Point(100.0, 100.0)).unwrap();
    h.drag_to(130.0, 90.0).unwrap();
    let after = h.app().camera().placement().unwrap();
    assert_eq!((after.x - before.x, after.y - before.y), (30.0, -10.0));
}

#[test]
fn the_picture_follows_the_pointer_while_space_is_held() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    h.hover(Selector::Point(100.0, 100.0)).unwrap();
    let before = h.app().camera().placement().unwrap();
    h.press_key(Key::Space, Modifiers::NONE).unwrap();
    for x in [101.0, 111.0, 121.0] {
        h.hover(Selector::Point(x, 100.0)).unwrap();
    }
    h.release_key(Key::Space, Modifiers::NONE).unwrap();
    h.hover(Selector::Point(300.0, 200.0)).unwrap();
    let after = h.app().camera().placement().unwrap();
    assert_eq!((after.x - before.x, after.y), (20.0, before.y));
}

#[test]
fn keys_bound_to_a_movement_move_for_as_long_as_they_are_down() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open_with("bindings = { pan_left = [\"J\"], zoom_in = [\"add\"] }", "1.png");
    let x = |h: &zelazo::test::Harness<_>| -> f64 {
        let h: &zelazo::test::Harness<imagia_viewer::app::Viewer> = h;
        h.app().camera().placement().unwrap().x
    };
    let start = x(&h);
    h.press_key(Key::Char('j'), Modifiers::NONE).unwrap();
    for _ in 0..50 {
        h.advance(8);
    }
    let moved = x(&h);
    assert!(moved > start + 5.0, "{start} to {moved}");
    h.release_key(Key::Char('j'), Modifiers::NONE).unwrap();
    h.advance(500);
    assert_eq!(x(&h), moved);
    h.press_key(Key::Char('+'), Modifiers::NONE).unwrap();
    for _ in 0..50 {
        h.advance(8);
    }
    assert!(h.app().camera().zoom() > 1.05);
    h.send(Msg::Focused(false));
    let zoom = h.app().camera().zoom();
    h.advance(500);
    assert_eq!(
        h.app().camera().zoom().to_bits(),
        zoom.to_bits(),
        "another window took the release"
    );
}

#[test]
fn a_double_click_and_the_keys_switch_full_screen_and_escape_leaves_it() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    h.double_click(Selector::Point(200.0, 200.0)).unwrap();
    assert_eq!(h.take_window_requests(), [WindowRequest::Fullscreen(true)]);
    assert!(h.rect("bar").is_err());
    press(&mut h, Key::Escape);
    assert_eq!(h.take_window_requests(), [WindowRequest::Fullscreen(false)]);
    assert!(h.rect("bar").is_ok());
    press(&mut h, Key::F(11));
    assert_eq!(h.take_window_requests(), [WindowRequest::Fullscreen(true)]);
}

#[test]
fn a_dense_display_shows_a_pixel_of_the_picture_on_a_pixel_of_the_screen() {
    let desk = Desk::new(&[("1.png", png(100, 50, RED))]);
    let mut h = desk.open("1.png");
    h.set_scale(2.0);
    h.display_list().unwrap();
    h.settle();
    assert_eq!(h.app().camera().zoom(), 1.0);
    let tile = h.rect("tile-0").unwrap();
    assert_eq!((tile.width, tile.height), (50.0, 25.0));
}
