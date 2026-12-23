//! What made emulsion crash: files and folders that are broken, empty, enormous or gone.

use std::fs;

use imagia_viewer::app::Msg;
use zelazo::{
    app::{FileDrop, Key},
    test::Selector,
};

use crate::support::{BLUE, CTRL, Desk, RED, chord, corpus, pixel, png, press, shown_name, view};

const EVERY_KEY: [Key; 14] = [
    Key::Right,
    Key::Left,
    Key::Char('q'),
    Key::Char('f'),
    Key::Char('e'),
    Key::Char('s'),
    Key::Char('p'),
    Key::Space,
    Key::Enter,
    Key::Enter,
    Key::PageDown,
    Key::PageUp,
    Key::Char('1'),
    Key::Delete,
];

#[test]
fn without_any_picture_every_key_and_button_is_harmless() {
    let empty = Desk::new(&[]);
    let nowhere = empty.path("no/such/folder/picture.png");
    for path in [None, Some(empty.dir.path().to_owned()), Some(nowhere)] {
        let mut h = view(empty.start("", path));
        for key in EVERY_KEY {
            press(&mut h, key);
        }
        chord(&mut h, Key::Char('c'), CTRL);
        for key in [
            "original-size",
            "fit-best",
            "fit-stretch",
            "shade",
            "toggle-help",
            "slider",
        ] {
            h.click(key).unwrap();
            h.settle();
        }
        h.pinch(Selector::Point(100.0, 100.0), 1.5).unwrap();
        h.send(Msg::Focused(true));
        h.settle();
        h.advance(7000);
        h.display_list().unwrap();
    }
}

#[test]
fn a_broken_file_says_so_in_the_title_and_the_rest_of_the_folder_works() {
    let desk = Desk::with_pictures(&["1.png", "3.png"]);
    desk.write("2.png", b"\x89PNG\r\n\x1a\nnothing more");
    desk.write("4.gif", b"");
    let mut h = desk.open("2.png");
    assert_eq!(shown_name(&h), "failed 2.png");
    assert_eq!(h.app().title(), "[ FAILED TO OPEN ] 2.png : I M A G I A");
    press(&mut h, Key::Delete);
    assert!(desk.path("2.png").exists(), "only what is seen is deleted");
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "3.png");
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "failed 4.gif");
}

#[test]
fn an_svg_without_a_size_and_a_cut_file_do_not_stop_the_viewer() {
    let mut cut = png(300, 300, RED);
    cut.truncate(cut.len() * 2 / 3);
    let desk = Desk::new(&[
        (
            "1.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0"/>"#.to_vec(),
        ),
        ("2.png", cut),
        ("3.tif", corpus("tiff/src00-61x37-gray-1bit.tif")),
    ]);
    let mut h = desk.open("1.svg");
    for _ in 0..3 {
        press(&mut h, Key::Right);
        h.display_list().unwrap();
    }
}

#[test]
fn the_folder_may_disappear() {
    let desk = Desk::with_pictures(&["1.png", "2.png"]);
    let mut h = desk.open("1.png");
    fs::remove_dir_all(desk.dir.path()).unwrap();
    h.send(Msg::Focused(true));
    h.settle();
    assert_eq!(shown_name(&h), "nothing");
    press(&mut h, Key::Right);
}

#[test]
fn a_picture_larger_than_a_texture_is_shown_whole() {
    let desk = Desk::new(&[("wide.png", png(9000, 20, RED))]);
    let mut h = desk.open("wide.png");
    for x in [1, 263, 264, 527, 528, 578] {
        assert_eq!(pixel(&mut h, x, 263), RED, "at {x}");
    }
    press(&mut h, Key::Char('q'));
    assert!(h.rect("tile-0").is_err(), "a tile outside of the window is left out");
    assert_eq!(pixel(&mut h, 290, 263), RED);
}

#[test]
fn the_extremes_of_the_zoom_can_be_drawn() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    for factor in [1000.0, 1000.0, 1e-6, 1e-6] {
        h.pinch(Selector::Point(290.0, 263.0), factor).unwrap();
        h.png().unwrap();
    }
}

#[test]
fn a_neighbour_that_does_not_fit_in_memory_is_not_read_over_and_over() {
    let desk = Desk::new(&[("1.png", png(500, 500, RED)), ("2.png", png(1000, 900, BLUE))]);
    let mut start = desk.start("", Some(desk.path("1.png")));
    start.capacity = 4_100_000;
    let mut h = view(start);
    assert_eq!(shown_name(&h), "1.png");
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "2.png");
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "1.png");
}

#[test]
fn a_small_file_that_claims_to_be_enormous_is_refused() {
    const HEIGHT_AT: usize = 22;
    let mut bytes = corpus("bmp/src00-61x37-rgb24.bmp");
    bytes[HEIGHT_AT..HEIGHT_AT + 4].copy_from_slice(&2_000_000_u32.to_le_bytes());
    let desk = Desk::new(&[("1.bmp", bytes)]);
    let mut start = desk.start("", Some(desk.path("1.bmp")));
    start.capacity = 3 << 30;
    let h = view(start);
    assert_eq!(shown_name(&h), "failed 1.bmp");
}

#[test]
fn a_file_that_failed_is_tried_again_when_the_window_is_come_back_to() {
    let desk = Desk::new(&[("1.png", b"\x89PNG\r\n\x1a\nnothing more".to_vec())]);
    let path = desk.path("1.png");
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    let mut h = desk.open("1.png");
    assert_eq!(shown_name(&h), "failed 1.png");
    desk.write("1.png", &png(100, 50, RED));
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(modified).unwrap();
    h.send(Msg::Focused(true));
    h.settle();
    assert_eq!(shown_name(&h), "1.png");
}

#[test]
fn an_empty_folder_dropped_on_the_window_leaves_no_picture_of_the_last_one() {
    let desk = Desk::with_pictures(&["1.png"]);
    let empty = Desk::new(&[]);
    let mut h = desk.open("1.png");
    h.send(Msg::Files(FileDrop::Dropped(vec![empty.dir.path().to_owned()])));
    h.settle();
    assert_eq!(shown_name(&h), "nothing");
    press(&mut h, Key::Delete);
    assert!(desk.path("1.png").exists());
}
