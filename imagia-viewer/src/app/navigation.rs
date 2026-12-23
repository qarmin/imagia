//! Which file is wanted: opened, stepped to, slid to, played, dropped or left after a deletion.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use zelazo::app::{FileDrop, Task};

use super::{Msg, Shown, Viewer, milliseconds};
use crate::{
    folder::{self, Scan, ScanRequest},
    loader::Purpose,
    pictures::Picture,
    playback::Playing,
    services::report,
};

const SCAN: &str = "scan";
const PLAYBACK_TIMER: &str = "playback";
/// How far from the shown picture others are decoded ahead.
const NEIGHBOURS: i64 = 2;
/// Files decoded at the same time: a few, since each decoder uses several threads of its own.
const LOADING_AT_ONCE: usize = 3;

impl Viewer {
    /// Opens a picture at once and its folder when it is read, or the first picture of a folder.
    pub(super) fn open(&mut self, path: &Path) -> Task<Msg> {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
        self.steps_waiting = 0;
        if path.is_dir() {
            self.target = None;
            self.folder.change_to(&path);
            return self.scan();
        }
        if let Some(folder) = path.parent() {
            self.folder.change_to(folder);
        }
        Task::batch([self.go_to(&path), self.scan()])
    }

    fn scan(&self) -> Task<Msg> {
        let request = ScanRequest {
            folder: self.folder.path().to_owned(),
            current: self.target.clone(),
            known: self.pictures.read_files(),
        };
        Task::run(move || Msg::Scanned(Arc::new(folder::scan(&request)))).named(SCAN)
    }

    /// Looks for what changed in the folder since it was read.
    pub(super) fn rescan(&self) -> Task<Msg> {
        if self.folder.path().as_os_str().is_empty() {
            return Task::none();
        }
        self.scan()
    }

    pub(super) fn scanned(&mut self, scan: &Scan) -> Task<Msg> {
        if scan.folder != self.folder.path() {
            return Task::none();
        }
        if let Some(error) = &scan.error {
            report(&format!("{}: {error}", scan.folder.display()));
        }
        self.folder.set_files(scan.files.clone());
        self.shuffle.clear();
        for path in &scan.changed {
            self.pictures.forget(path);
        }
        self.pictures.forget_failed();
        let steps = std::mem::take(&mut self.steps_waiting);
        let next = match &self.target {
            // Its place now holds the one that followed.
            Some(target) if scan.current_gone && !target.exists() => {
                let next = self.folder.step(Some(target), steps).cloned();
                self.pictures.forget(&target.clone());
                if next.is_none() {
                    return self.show_nothing();
                }
                next
            }
            Some(target) if steps == 0 => Some(target.clone()),
            target => self.folder.step(target.as_deref(), steps).cloned(),
        };
        match next {
            Some(path) => self.go_to(&path),
            // A folder without pictures was opened.
            None if self.target.is_none() => self.show_nothing(),
            None => Task::none(),
        }
    }

    /// Makes `path` the wanted picture.
    pub(super) fn go_to(&mut self, path: &Path) -> Task<Msg> {
        let is_new = self.target.as_deref() != Some(path);
        self.target = Some(path.to_owned());
        if is_new {
            self.pictures.forgive();
        }
        self.trim();
        let load = self.pictures.load(path, Purpose::Wanted, Msg::Loaded);
        let is_shown = !is_new && load.is_none() && self.shown.path().is_some_and(|shown| shown == path);
        let show = if is_shown { self.prefetch() } else { self.show_target() };
        Task::batch([load, show])
    }

    pub(super) fn step(&mut self, steps: i64) -> Task<Msg> {
        if !self.folder.is_ready() {
            self.steps_waiting += steps;
            return Task::none();
        }
        match self.folder.step(self.target.as_deref(), steps).cloned() {
            Some(path) => self.go_to(&path),
            None => Task::none(),
        }
    }

    fn go_to_index(&mut self, index: usize) -> Task<Msg> {
        match self.folder.get(index).cloned() {
            Some(path) if self.target.as_ref() != Some(&path) => self.go_to(&path),
            _ => Task::none(),
        }
    }

    /// The index of the wanted picture, for the slider.
    pub(crate) fn index(&self) -> Option<usize> {
        self.folder.index_of(self.target.as_deref()?)
    }

    pub(super) fn slide(&mut self, share: f32) -> Task<Msg> {
        let count = self.folder.len();
        if count == 0 {
            return Task::none();
        }
        let steps = count as f64;
        let share = f64::from(share).clamp(0.0, 1.0);
        let index = (share * (1.0 + 1.0 / steps) * (steps - 1.0)).floor() as usize;
        self.go_to_index(index.min(count - 1))
    }

    fn trim(&mut self) {
        let index = self.index();
        let (folder, target, shown) = (&self.folder, &self.target, self.shown.path());
        self.pictures.trim(NEIGHBOURS as usize, |path| {
            if Some(path) == target.as_deref() || Some(path) == shown.map(PathBuf::as_path) {
                return 0;
            }
            let distance = index.zip(folder.index_of(path)).map(|(a, b)| folder.distance(a, b));
            distance.unwrap_or(usize::MAX)
        });
    }

    /// Decodes the pictures that are likely to be next, once the wanted one is there.
    pub(super) fn prefetch(&mut self) -> Task<Msg> {
        self.trim();
        let Some(target) = self.target.clone() else {
            return Task::none();
        };
        if !self.folder.is_ready() || self.pictures.get(&target).is_none_or(Picture::is_waiting) {
            return Task::none();
        }
        let next = if self.playing == Playing::Shuffled {
            let index = self.shuffle.peek(self.folder.len());
            index
                .and_then(|index| self.folder.get(index))
                .cloned()
                .into_iter()
                .collect()
        } else {
            let around = (1..=NEIGHBOURS).flat_map(|distance| [distance, -distance]);
            let around = around.filter_map(|steps| self.folder.step(Some(&target), steps).cloned());
            around.collect::<Vec<_>>()
        };
        let mut tasks = Vec::new();
        for path in next {
            if self.pictures.loading() >= LOADING_AT_ONCE || !self.pictures.has_room() {
                break;
            }
            if !self.pictures.was_crowded_out(&path) {
                tasks.push(self.pictures.load(&path, Purpose::Ahead, Msg::Loaded));
            }
        }
        Task::batch(tasks)
    }

    /// Starts `playing`, or stops it when it runs already.
    pub(super) fn toggle_playing(&mut self, playing: Playing) -> Task<Msg> {
        self.playback_late = false;
        self.shuffle.clear();
        self.playing = if self.playing == playing {
            Playing::Nothing
        } else {
            playing
        };
        match self.playing.step_ms() {
            Some(step_ms) => {
                let wait = self.playback.start(self.clock.now_ms(), step_ms);
                Task::timer(PLAYBACK_TIMER, milliseconds(wait), Msg::PlaybackDue)
            }
            None => Task::cancel_timer(PLAYBACK_TIMER),
        }
    }

    pub(super) fn playback_due(&mut self) -> Task<Msg> {
        let Some(step_ms) = self.playing.step_ms() else {
            return Task::keep_view();
        };
        // A picture that takes longer than its turn slows the playback down, none is skipped.
        if self.shown.path() != self.target.as_ref() {
            self.playback_late = true;
            return Task::keep_view();
        }
        self.playback_late = false;
        let wait = self.playback.next(self.clock.now_ms(), step_ms);
        let next = if self.playing == Playing::Shuffled {
            let index = self.shuffle.take(self.folder.len());
            index.map_or_else(Task::none, |index| self.go_to_index(index))
        } else {
            self.step(1)
        };
        Task::batch([next, Task::timer(PLAYBACK_TIMER, milliseconds(wait), Msg::PlaybackDue)])
    }

    /// Another picture came to the screen.
    pub(super) fn picture_changed(&mut self) -> Task<Msg> {
        if self.playback_late {
            self.playback_due()
        } else {
            Task::none()
        }
    }

    /// Files dragged over the window are shown for as long as they are there and opened when let go.
    pub(super) fn files(&mut self, drop: FileDrop) -> Task<Msg> {
        match drop {
            FileDrop::Hovered(files) => {
                let Some(file) = files.first() else { return Task::none() };
                self.before_hover.get_or_insert_with(|| self.target.clone());
                self.open(file)
            }
            FileDrop::Dropped(files) => {
                self.before_hover = None;
                files.first().map_or_else(Task::none, |file| self.open(file))
            }
            FileDrop::Left => match self.before_hover.take() {
                Some(Some(path)) => self.open(&path),
                Some(None) => self.show_nothing(),
                None => Task::none(),
            },
        }
    }

    /// The file on the screen, for what is done to it: nothing while it could not be opened.
    pub(super) fn shown_file(&self) -> Option<PathBuf> {
        match &self.shown {
            Shown::Picture { path, .. } => Some(path.clone()),
            Shown::Nothing | Shown::Failed { .. } => None,
        }
    }
}
