use std::fs;

use imagia_viewer::app::Msg;
use zelazo::{
    app::{FileDrop, Key, Modifiers},
    test::Selector,
};

use crate::support::{BLUE, CTRL, Desk, RED, chord, pixel, png, press, shown_name, view};

#[test]
fn the_keys_walk_through_the_folder_in_natural_order_and_round_its_ends() {
    let desk = Desk::with_pictures(&["img1.png", "img2.png", "img10.png"]);
    desk.write("notes.txt", b"not a picture");
    let mut h = desk.open("img2.png");
    assert_eq!(shown_name(&h), "img2.png");
    assert_eq!(h.app().title(), "img2.png : I M A G I A");
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "img10.png");
    press(&mut h, Key::Char('d'));
    assert_eq!(shown_name(&h), "img1.png");
    press(&mut h, Key::PageUp);
    assert_eq!(shown_name(&h), "img10.png");
}

#[test]
fn a_folder_opens_at_its_first_picture() {
    let desk = Desk::with_pictures(&["b.png", "a.png"]);
    let h = view(desk.start("", Some(desk.dir.path().to_owned())));
    assert_eq!(shown_name(&h), "a.png");
}

#[test]
fn steps_taken_before_the_folder_is_read_are_made_afterwards() {
    let desk = Desk::with_pictures(&["1.png", "2.png", "3.png", "4.png"]);
    let mut h = imagia_viewer::cli::harness(
        desk.start("", Some(desk.path("1.png"))),
        Box::new(zelazo::app::InlineExecutor::new()),
    )
    .size(580, 558);
    for _ in 0..2 {
        h.press_key(Key::Right, Modifiers::NONE).unwrap();
    }
    h.settle();
    assert_eq!(shown_name(&h), "3.png");
}

#[test]
fn the_slider_jumps_and_scrubs() {
    let desk = Desk::with_pictures(&["1.png", "2.png", "3.png", "4.png", "5.png"]);
    let mut h = desk.open("1.png");
    let slider = h.rect("slider").unwrap();
    let y = slider.y + slider.height / 2.0;
    h.press_down(Selector::Point(slider.x + slider.width / 2.0, y)).unwrap();
    h.settle();
    assert_eq!(shown_name(&h), "3.png");
    h.drag_to(slider.x + slider.width + 50.0, y).unwrap();
    h.settle();
    assert_eq!(shown_name(&h), "5.png");
    h.drag_to(0.0, y).unwrap();
    h.settle();
    assert_eq!(shown_name(&h), "1.png");
}

#[test]
fn a_deleted_picture_is_followed_by_the_next_and_the_last_one_leaves_nothing() {
    let desk = Desk::with_pictures(&["1.png", "2.png", "3.png"]);
    let mut h = desk.open("2.png");
    press(&mut h, Key::Delete);
    assert!(!desk.path("2.png").exists());
    assert_eq!(shown_name(&h), "3.png");
    press(&mut h, Key::Delete);
    assert_eq!(shown_name(&h), "1.png", "behind the last comes the first");
    press(&mut h, Key::Delete);
    assert_eq!(shown_name(&h), "nothing");
    assert_eq!(h.app().title(), "[ none ] : I M A G I A");
    for key in [Key::Right, Key::Left, Key::Delete, Key::Char('p'), Key::Char('q')] {
        press(&mut h, key);
    }
    h.advance(10_000);
}

#[test]
fn coming_back_to_the_window_finds_what_changed_in_the_folder() {
    let desk = Desk::with_pictures(&["1.png", "3.png"]);
    let mut h = desk.open("1.png");
    assert_eq!(pixel(&mut h, 290, 263), RED);
    desk.write("2.png", &png(10, 10, RED));
    desk.write("1.png", &png(100, 50, BLUE));
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    fs::File::options()
        .write(true)
        .open(desk.path("1.png"))
        .unwrap()
        .set_modified(later)
        .unwrap();
    h.send(Msg::Focused(true));
    h.settle();
    assert_eq!(h.app().folder().len(), 3);
    assert_eq!(pixel(&mut h, 290, 263), BLUE, "the changed file was read again");
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "2.png");
    fs::remove_file(desk.path("2.png")).unwrap();
    h.send(Msg::Focused(true));
    h.settle();
    assert_eq!(shown_name(&h), "3.png", "a file deleted elsewhere is left for the next");
}

#[test]
fn files_dragged_over_the_window_are_a_preview_until_they_are_dropped() {
    let desk = Desk::with_pictures(&["1.png", "2.png"]);
    let other = Desk::with_pictures(&["a.png", "b.png"]);
    let mut h = desk.open("2.png");
    h.send(Msg::Files(FileDrop::Hovered(vec![other.path("a.png")])));
    h.settle();
    assert_eq!(shown_name(&h), "a.png");
    h.send(Msg::Files(FileDrop::Left));
    h.settle();
    assert_eq!(shown_name(&h), "2.png");
    h.send(Msg::Files(FileDrop::Hovered(vec![other.path("a.png")])));
    h.send(Msg::Files(FileDrop::Dropped(vec![other.path("a.png")])));
    h.settle();
    press(&mut h, Key::Right);
    assert_eq!(shown_name(&h), "b.png");
}

#[test]
fn a_command_of_the_user_gets_the_file() {
    let desk = Desk::with_pictures(&["1.png"]);
    let config = r#"
        [[commands]]
        input = ["Ctrl+E"]
        program = "gimp"
        args = ["--file=${img}", "${folder}"]
    "#;
    let mut h = desk.open_with(config, "1.png");
    chord(&mut h, Key::Char('e'), CTRL);
    let expected = format!(
        "gimp --file={} {}",
        desk.path("1.png").display(),
        desk.dir.path().display()
    );
    assert_eq!(*desk.launched.lock().unwrap(), [expected]);
}

#[test]
fn the_picture_is_copied_as_png() {
    let desk = Desk::with_pictures(&["1.png"]);
    let mut h = desk.open("1.png");
    chord(&mut h, Key::Char('c'), CTRL);
    let copied = imagia::decode(&h.clipboard_data("image/png").unwrap()).unwrap();
    assert_eq!((copied.width(), copied.height()), (100, 50));
    assert!(h.rect("notice").is_ok());
    h.advance(3100);
    assert!(h.rect("notice").is_err());
}
