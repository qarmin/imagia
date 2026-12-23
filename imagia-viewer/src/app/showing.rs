//! What is on the screen: the picture the user asked for once it is decoded, and the frames of an animation.

use std::{path::PathBuf, sync::Arc};

use zelazo::app::Task;

use super::{Msg, Viewer, milliseconds};
use crate::{
    drawing::{Drawing, Drawn},
    loader::Purpose,
    pictures::{LoadEvent, Picture},
    playback::{Beat, Playing},
    reel::{Reel, Reeled, Turn},
    services::report,
    tiles::Tiles,
};

const FRAME_TIMER: &str = "frame";

#[derive(Clone, Debug, Default)]
pub enum Shown {
    #[default]
    Nothing,
    Failed {
        path: PathBuf,
        reason: Arc<str>,
    },
    Picture {
        path: PathBuf,
        /// Kept apart from the pictures in memory, so that a picture read again stays until the new one is there.
        tiles: Arc<Tiles>,
    },
}

impl Shown {
    pub fn path(&self) -> Option<&PathBuf> {
        match self {
            Self::Nothing => None,
            Self::Failed { path, .. } | Self::Picture { path, .. } => Some(path),
        }
    }
}

#[derive(Default)]
pub(super) struct Animation {
    /// `Picture::id` of the one it belongs to.
    picture: u64,
    frame: usize,
    beat: Beat,
    /// The next frame is due and not decoded yet.
    late: bool,
    /// The frames behind those that are kept, from the second frame on.
    reel: Option<Reel>,
}

impl Viewer {
    pub(super) fn loaded(&mut self, event: LoadEvent) -> Task<Msg> {
        let path = Arc::clone(&event.path);
        if !self.pictures.take(event) {
            return Task::keep_view();
        }
        if self.target.as_deref() != Some(&*path) {
            return Task::batch([Task::keep_view(), self.prefetch()]);
        }
        // Its turn came while it was looked at as a neighbour, which was too large for that.
        if self.pictures.get(&path).is_none() {
            return self.pictures.load(&path, Purpose::Wanted, Msg::Loaded);
        }
        if self.shown_is_target() {
            let more = if self.animation.late {
                self.next_frame()
            } else {
                Task::none()
            };
            return Task::batch([more, self.prefetch()]);
        }
        self.show_target()
    }

    fn wanted_picture(&self) -> Option<&Picture> {
        self.pictures.get(self.target.as_ref()?)
    }

    /// The screen shows what was asked for last, in the version that is in memory.
    fn shown_is_target(&self) -> bool {
        match (&self.shown, self.wanted_picture()) {
            (Shown::Picture { path, .. }, Some(picture)) => {
                Some(path) == self.target.as_ref() && picture.id == self.animation.picture && !picture.is_waiting()
            }
            _ => false,
        }
    }

    /// Puts the target on the screen if it is decoded, else leaves there what was.
    pub(super) fn show_target(&mut self) -> Task<Msg> {
        let Some(target) = self.target.clone() else {
            return self.show_nothing();
        };
        let Some(picture) = self.pictures.get(&target).filter(|picture| !picture.is_waiting()) else {
            return Task::none();
        };
        let mut tasks = vec![Task::cancel_timer(FRAME_TIMER)];
        self.drawing = None;
        self.animation = Animation {
            picture: picture.id,
            ..Animation::default()
        };
        if let Some(first) = picture.frames.first() {
            let (tiles, delay_ms) = (Arc::clone(&first.tiles), first.delay_ms);
            self.camera.set_picture(Some((tiles.width, tiles.height)));
            if first.is_drawing {
                let (assets, memory) = (self.pictures.assets(), self.pictures.memory());
                self.drawing = Some(Drawing::new(&target, assets, memory, (tiles.width, tiles.height)));
            }
            self.shown = Shown::Picture { path: target, tiles };
            let wait = self.animation.beat.start(self.clock.now_ms(), delay_ms);
            if self.is_animated() {
                tasks.push(Task::timer(FRAME_TIMER, milliseconds(wait), Msg::FrameDue));
            }
        } else {
            let reason = picture.error.clone().unwrap_or_else(|| "no picture in it".into());
            report(&format!("{}: {reason}", target.display()));
            self.camera.set_picture(None);
            self.shown = Shown::Failed { path: target, reason };
        }
        tasks.push(self.picture_changed());
        tasks.push(self.prefetch());
        Task::batch(tasks)
    }

    pub(super) fn show_nothing(&mut self) -> Task<Msg> {
        self.target = None;
        self.shown = Shown::Nothing;
        self.playing = Playing::Nothing;
        self.animation = Animation::default();
        self.drawing = None;
        self.camera.set_picture(None);
        Task::cancel_timer(FRAME_TIMER)
    }

    /// Has an enlarged SVG drawn at the zoom.
    pub(super) fn sharpen(&mut self) -> Task<Msg> {
        let drawing = self.drawing.as_mut();
        drawing.map_or_else(Task::none, |drawing| drawing.sharpen(&self.camera, Msg::Drawn))
    }

    pub(super) fn drawn(&mut self, drawn: &Drawn) -> Task<Msg> {
        if self.drawing.as_mut().is_some_and(|drawing| drawing.take_in(drawn)) {
            Task::none()
        } else {
            Task::keep_view()
        }
    }

    /// There is more than one frame, or there may be.
    fn is_animated(&self) -> bool {
        self.wanted_picture()
            .is_some_and(|picture| picture.frames.len() > 1 || picture.continues || !picture.complete)
    }

    pub(super) fn next_frame(&mut self) -> Task<Msg> {
        // While another picture is being decoded the one on the screen stands still.
        if !self.shown_is_target() || !self.is_animated() {
            self.animation.late = false;
            return Task::keep_view();
        }
        let following = self.animation.frame + 1;
        let Some(picture) = self.wanted_picture() else {
            return Task::none();
        };
        let (kept, continues) = (picture.frames.get(following).cloned(), picture.continues);
        let first = picture.frames.first().filter(|_| picture.complete).cloned();
        let next = if let Some(kept) = kept {
            Some((following, kept))
        } else if continues {
            match self.animation.reel.as_mut().and_then(Reel::advance) {
                Some(Turn::Frame(frame)) => Some((following, frame)),
                Some(Turn::RoundEnds) => first.map(|first| (0, first)),
                None => None,
            }
        } else {
            first.map(|first| (0, first))
        };
        let wind = self.wind_reel();
        self.animation.late = next.is_none();
        let Some((index, frame)) = next else {
            return Task::batch([Task::keep_view(), wind]);
        };
        if let Shown::Picture { tiles, .. } = &mut self.shown {
            *tiles = frame.tiles;
            self.camera.set_picture(Some((tiles.width, tiles.height)));
        }
        self.animation.frame = index;
        let wait = self.animation.beat.next(self.clock.now_ms(), frame.delay_ms);
        Task::batch([Task::timer(FRAME_TIMER, milliseconds(wait), Msg::FrameDue), wind])
    }

    /// Has the next of the frames that are not kept decoded.
    fn wind_reel(&mut self) -> Task<Msg> {
        let Some(target) = &self.target else {
            return Task::none();
        };
        let Some(picture) = self.pictures.get(target).filter(|picture| picture.continues) else {
            return Task::none();
        };
        let (assets, memory) = (self.pictures.assets(), self.pictures.memory());
        let reel = &mut self.animation.reel;
        reel.get_or_insert_with(|| Reel::new(target, assets, memory, picture.frames.len()))
            .wind(Msg::Reeled)
    }

    pub(super) fn reeled(&mut self, reeled: &Reeled) -> Task<Msg> {
        let is_new = self.animation.reel.as_mut().is_some_and(|reel| reel.take_in(reeled));
        if is_new && self.animation.late {
            return self.next_frame();
        }
        let wind = if is_new && self.shown_is_target() {
            self.wind_reel()
        } else {
            Task::none()
        };
        Task::batch([Task::keep_view(), wind])
    }
}
