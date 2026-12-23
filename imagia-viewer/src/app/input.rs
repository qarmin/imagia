//! Keys and the pointer.

use std::sync::Arc;

use zelazo::app::{ClipboardData, Key, KeyChord, Task, WindowRequest};

use super::{KeyPan, Msg, Notice, Viewer, milliseconds};
use crate::{
    camera::{Axis, Direction, Point, Scaling},
    config::Antialias,
    keys::Action,
    loader,
    playback::Playing,
    services::report,
};

pub(super) const FLIGHT_TIMER: &str = "flight";
const FLIGHT_STEP_MS: u64 = 8;
const HINT_TIMER: &str = "hint";
const HINT_MS: u64 = 1500;
const NOTICE_TIMER: &str = "notice";
const NOTICE_MS: u64 = 3000;
const PNG_MIME: &str = "image/png";

/// The movement a key makes for as long as it is down.
const fn movement(action: Action) -> Option<(Axis, Direction)> {
    match action {
        Action::ZoomIn => Some((Axis::Zoom, Direction::Positive)),
        Action::ZoomOut => Some((Axis::Zoom, Direction::Negative)),
        Action::PanLeft => Some((Axis::Horizontal, Direction::Positive)),
        Action::PanRight => Some((Axis::Horizontal, Direction::Negative)),
        Action::PanUp => Some((Axis::Vertical, Direction::Positive)),
        Action::PanDown => Some((Axis::Vertical, Direction::Negative)),
        _ => None,
    }
}

impl KeyPan {
    fn hold(&mut self, action: Action, held: bool) {
        match action {
            Action::Pan => self.free = held,
            Action::PanVertically => self.vertical = held,
            Action::PanHorizontally => self.horizontal = held,
            _ => return,
        }
        if !self.is_on() {
            self.last = None;
        }
    }
}

impl Viewer {
    pub(super) fn key_down(&mut self, chord: KeyChord) -> Task<Msg> {
        let mut tasks: Vec<_> = self
            .keymap
            .actions(chord)
            .into_iter()
            .map(|action| self.act(action))
            .collect();
        let commands = self.keymap.commands(chord);
        if let Some(file) = self.shown_file().filter(|_| !commands.is_empty()) {
            for command in commands.iter().filter_map(|index| self.config.commands.get(*index)) {
                (self.services.launch)(command.command(&file));
            }
        }
        tasks.retain(|task| !task.is_none());
        Task::batch(tasks)
    }

    pub(super) fn key_up(&mut self, key: Key) -> Task<Msg> {
        for action in self.keymap.actions_of_key(key) {
            self.key_pan.hold(action, false);
            if let Some((axis, direction)) = movement(action) {
                self.flight.release(axis, direction);
            }
        }
        if self.flight.is_moving() {
            Task::none()
        } else {
            Task::cancel_timer(FLIGHT_TIMER)
        }
    }

    fn act(&mut self, action: Action) -> Task<Msg> {
        match action {
            Action::ToggleFullscreen => return self.set_fullscreen(!self.fullscreen),
            Action::Escape if self.fullscreen => return self.set_fullscreen(false),
            Action::Escape => return Task::quit(),
            Action::Next => return self.step(1),
            Action::Previous => return self.step(-1),
            Action::OriginalSize => self.camera.set_original_size(),
            Action::FitStretch => self.set_scaling(Scaling::FitStretch),
            Action::FitBest => self.set_scaling(Scaling::FitBest),
            Action::Delete => return self.delete(),
            Action::Copy => return self.copy(),
            Action::PlayFolder => return self.toggle_playing(Playing::Film),
            Action::Present => return self.toggle_playing(Playing::Presentation),
            Action::PresentShuffled => return self.toggle_playing(Playing::Shuffled),
            Action::ToggleAntialias => self.set_antialias(self.antialias.toggled(self.camera.zoom())),
            Action::AutomaticAntialias => self.set_antialias(Antialias::Auto),
            Action::Pan | Action::PanVertically | Action::PanHorizontally => self.key_pan.hold(action, true),
            Action::ZoomIn | Action::ZoomOut | Action::PanLeft | Action::PanRight | Action::PanUp | Action::PanDown => {
                return self.take_off(action);
            }
        }
        Task::none()
    }

    fn take_off(&mut self, action: Action) -> Task<Msg> {
        let Some((axis, direction)) = movement(action) else {
            return Task::none();
        };
        let was_moving = self.flight.is_moving();
        self.flight.press(axis, direction);
        if was_moving {
            return Task::none();
        }
        self.flight_at_ms = self.clock.now_ms();
        Task::timer(FLIGHT_TIMER, milliseconds(FLIGHT_STEP_MS), Msg::FlightDue)
    }

    pub(super) fn fly(&mut self) -> Task<Msg> {
        if !self.flight.is_moving() {
            return Task::keep_view();
        }
        let now_ms = self.clock.now_ms();
        let seconds = now_ms.saturating_sub(self.flight_at_ms) as f64 / 1000.0;
        self.flight_at_ms = now_ms;
        self.flight.advance(&mut self.camera, seconds, f64::from(self.scale));
        Task::timer(FLIGHT_TIMER, milliseconds(FLIGHT_STEP_MS), Msg::FlightDue)
    }

    fn set_fullscreen(&mut self, fullscreen: bool) -> Task<Msg> {
        self.fullscreen = fullscreen;
        self.update_area();
        Task::window(WindowRequest::Fullscreen(fullscreen))
    }

    pub(super) fn pointer_down(&mut self, clicks: u8) -> Task<Msg> {
        if clicks > 0 && clicks.is_multiple_of(2) {
            self.set_fullscreen(!self.fullscreen)
        } else {
            Task::none()
        }
    }

    pub(super) fn pan(&mut self, dx: f32, dy: f32) {
        let scale = f64::from(self.scale);
        self.camera.pan(f64::from(dx) * scale, f64::from(dy) * scale);
    }

    pub(super) fn pointer_moved(&mut self, x: f32, y: f32) {
        let pan = self.key_pan;
        if let Some((last_x, last_y)) = self.key_pan.last.replace((x, y)) {
            let along = |axis: bool, distance: f32| if pan.free || axis { distance } else { 0.0 };
            self.pan(along(pan.horizontal, x - last_x), along(pan.vertical, y - last_y));
        }
    }

    pub(super) fn zoom_at(&mut self, x: f32, y: f32, factor: f32) {
        let scale = f64::from(self.scale);
        let anchor = Point::new(f64::from(x) * scale, f64::from(y) * scale);
        self.camera.zoom_by(f64::from(factor), anchor);
    }

    pub(super) fn show_hint(&mut self) -> Task<Msg> {
        self.hint = true;
        Task::timer(HINT_TIMER, milliseconds(HINT_MS), Msg::HideHint)
    }

    fn delete(&self) -> Task<Msg> {
        let Some(file) = self.shown_file() else {
            return Task::none();
        };
        let trash = Arc::clone(&self.services.trash);
        let errand = self.errands.begin();
        Task::run(move || {
            let result = trash(&file);
            drop(errand);
            Msg::Trashed(result)
        })
    }

    fn copy(&mut self) -> Task<Msg> {
        let Some(file) = self.shown_file() else {
            return Task::none();
        };
        self.notice = Some(Notice::CopyStarted);
        let memory = self.pictures.memory().clone();
        let encode = Task::run(move || {
            let png = loader::caught(|| loader::png(&file, &memory));
            Msg::PngReady(png.map(Arc::new).map_err(|error| error.to_string()))
        });
        Task::batch([Task::cancel_timer(NOTICE_TIMER), encode])
    }

    pub(super) fn png_ready(&mut self, result: Result<Arc<Vec<u8>>, String>) -> Task<Msg> {
        let hide = Task::timer(NOTICE_TIMER, milliseconds(NOTICE_MS), Msg::HideNotice);
        match result {
            Ok(png) => {
                self.notice = Some(Notice::CopyReady);
                let data = ClipboardData::new(PNG_MIME, Arc::unwrap_or_clone(png));
                Task::batch([Task::copy_data_to_clipboard([data]), hide])
            }
            Err(error) => {
                report(&format!("the picture was not copied: {error}"));
                self.notice = Some(Notice::CopyFailed);
                hide
            }
        }
    }
}
