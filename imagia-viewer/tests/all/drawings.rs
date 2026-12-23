use imagia_viewer::app::Viewer;
use zelazo::{
    app::Key,
    test::{Harness, Selector},
};

use crate::support::{BLUE, Desk, RED, pixel, png, press};

/// Blue, with a red bar from the left to 3.3 of 10 units.
const BAR: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10">
<rect width="10" height="10" fill="#1e1edc"/><rect width="3.3" height="10" fill="#dc1e1e"/></svg>"##;
const EDGE: f64 = 3.3;

/// The colours of the screen just left and right of the edge of the bar.
fn around_the_edge(h: &mut Harness<Viewer>) -> [[u8; 4]; 2] {
    let placement = h.app().camera().placement().unwrap();
    let edge = placement.x + placement.width * EDGE / 10.0;
    [edge - 3.0, edge + 3.0].map(|x| pixel(h, x as u32, 263))
}

#[test]
fn an_enlarged_drawing_has_sharp_edges_at_every_zoom() {
    let desk = Desk::new(&[("bar.svg", BAR.to_vec())]);
    let mut h = desk.open("bar.svg");
    press(&mut h, Key::Char('f'));
    assert_eq!(around_the_edge(&mut h), [RED, BLUE], "stretched to the window");
    for _ in 0..12 {
        let placement = h.app().camera().placement().unwrap();
        let edge = (placement.x + placement.width * EDGE / 10.0) as f32;
        h.pinch(Selector::Point(edge, 263.0), 1.7).unwrap();
        h.settle();
        let zoom = h.app().camera().zoom();
        assert_eq!(around_the_edge(&mut h), [RED, BLUE], "at {zoom}");
    }
    h.assert_clean();
}

#[test]
fn a_drawing_moved_in_the_window_is_drawn_where_it_was_not_seen_before() {
    let desk = Desk::new(&[("bar.svg", BAR.to_vec())]);
    let mut h = desk.open("bar.svg");
    h.pinch(Selector::Point(290.0, 263.0), 400.0).unwrap();
    h.settle();
    assert_eq!(pixel(&mut h, 290, 263), BLUE);
    h.press_down(Selector::Point(10.0, 100.0)).unwrap();
    h.drag_to(560.0, 100.0).unwrap();
    h.drag_to(700.0, 100.0).unwrap();
    h.release(Selector::Point(700.0, 100.0)).unwrap();
    h.settle();
    assert_eq!(around_the_edge(&mut h), [RED, BLUE]);
}

#[test]
fn what_was_drawn_at_the_zoom_is_freed_with_the_picture() {
    let desk = Desk::new(&[("1.svg", BAR.to_vec()), ("2.png", png(10, 10, RED))]);
    let mut h = desk.open("1.svg");
    let before = h.app().pictures_in_store();
    press(&mut h, Key::Char('f'));
    assert_eq!(h.app().pictures_in_store(), before + 1);
    press(&mut h, Key::Char('q'));
    assert_eq!(h.app().pictures_in_store(), before);
    press(&mut h, Key::Char('f'));
    press(&mut h, Key::Right);
    assert_eq!(h.app().pictures_in_store(), before);
}
