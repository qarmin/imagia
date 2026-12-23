//! What is on the screen: the picture the user asked for once it is decoded, and the frames of an animation.

use std::{path::PathBuf, sync::Arc};

use zelazo::app::Task;

use super::{Msg, Viewer, milliseconds};
use crate::{
    loader::Purpose,
    pictures::LoadEvent,
    playback::{Beat, Playing},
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

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Animation {
    frame: usize,
    beat: Beat,
    /// The next frame is due and not decoded yet.
    late: bool,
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

    /// The screen shows what was asked for last, in the version that is in memory.
    fn shown_is_target(&self) -> bool {
        let picture = self.target.as_ref().and_then(|target| self.pictures.get(target));
        match (&self.shown, picture) {
            (Shown::Picture { path, tiles }, Some(picture)) => {
                Some(path) == self.target.as_ref()
                    && picture
                        .frames
                        .get(self.animation.frame)
                        .is_some_and(|frame| Arc::ptr_eq(&frame.tiles, tiles))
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
        self.animation = Animation::default();
        if let Some(first) = picture.frames.first() {
            let (tiles, delay_ms) = (Arc::clone(&first.tiles), first.delay_ms);
            self.camera.set_picture(Some((tiles.width, tiles.height)));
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
        self.camera.set_picture(None);
        Task::cancel_timer(FRAME_TIMER)
    }

    /// There is more than one frame, or there may be.
    fn is_animated(&self) -> bool {
        let picture = self.target.as_ref().and_then(|target| self.pictures.get(target));
        picture.is_some_and(|picture| picture.frames.len() > 1 || !picture.complete)
    }

    pub(super) fn next_frame(&mut self) -> Task<Msg> {
        // While another picture is being decoded the one on the screen stands still.
        if !self.shown_is_target() || !self.is_animated() {
            self.animation.late = false;
            return Task::keep_view();
        }
        let picture = self.target.as_ref().and_then(|target| self.pictures.get(target));
        let Some(picture) = picture else { return Task::none() };
        let following = self.animation.frame + 1;
        let index = if following < picture.frames.len() {
            following
        } else if picture.complete {
            0
        } else {
            self.animation.late = true;
            return Task::keep_view();
        };
        let Some(frame) = picture.frames.get(index) else {
            return Task::none();
        };
        if let Shown::Picture { tiles, .. } = &mut self.shown {
            *tiles = Arc::clone(&frame.tiles);
            self.camera.set_picture(Some((tiles.width, tiles.height)));
        }
        self.animation.late = false;
        self.animation.frame = index;
        let wait = self.animation.beat.next(self.clock.now_ms(), frame.delay_ms);
        Task::timer(FRAME_TIMER, milliseconds(wait), Msg::FrameDue)
    }
}
