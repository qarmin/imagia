//! The decoded pictures kept in memory: the one on the screen, its neighbours, and as many others as fit.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use zelazo::{
    app::{Sender, Task},
    assets::SharedAssets,
};

use crate::{
    loader::{self, Cancel, Extent, Frame, LoadError, Purpose},
    memory::Memory,
    parcel::Parcel,
};

/// What a decoder sends about a file; `ticket` tells it from an older reading of the same file.
#[derive(Clone, Debug)]
pub struct LoadEvent {
    pub path: Arc<Path>,
    ticket: u64,
    news: News,
}

#[derive(Clone, Debug)]
enum News {
    Frame(Parcel<Frame>),
    Postponed,
    End(Result<Extent, Arc<str>>),
}

#[derive(Debug, Default)]
pub struct Picture {
    /// Tells it from another reading of the same file.
    pub id: u64,
    pub frames: Vec<Frame>,
    /// There are more frames than those kept here (`Reel`).
    pub continues: bool,
    /// No more frames come.
    pub complete: bool,
    pub error: Option<Arc<str>>,
}

impl Picture {
    /// Neither a frame nor a failure yet.
    pub fn is_waiting(&self) -> bool {
        self.frames.is_empty() && !self.complete
    }

    fn bytes(&self) -> u64 {
        self.frames.iter().map(|frame| frame.tiles.bytes()).sum()
    }
}

#[derive(Debug)]
struct Entry {
    ticket: u64,
    cancel: Cancel,
    modified: Option<SystemTime>,
    picture: Picture,
}

impl Drop for Entry {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

#[derive(Debug)]
pub struct Pictures {
    assets: SharedAssets,
    memory: Memory,
    entries: HashMap<PathBuf, Entry>,
    /// Did not fit next to the wanted picture: decoded ahead again, they would only be forgotten again, without end.
    crowded_out: HashSet<PathBuf>,
    last_ticket: u64,
}

impl Pictures {
    pub fn new(assets: SharedAssets, capacity: u64) -> Self {
        Self {
            assets,
            memory: Memory::new(capacity),
            entries: HashMap::new(),
            crowded_out: HashSet::new(),
            last_ticket: 0,
        }
    }

    pub fn assets(&self) -> &SharedAssets {
        &self.assets
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn get(&self, path: &Path) -> Option<&Picture> {
        self.entries.get(path).map(|entry| &entry.picture)
    }

    /// The files read and when they had been changed, for a check whether they are still the same.
    pub fn read_files(&self) -> Vec<(PathBuf, Option<SystemTime>)> {
        let entries = self.entries.iter();
        entries.map(|(path, entry)| (path.clone(), entry.modified)).collect()
    }

    pub fn forget(&mut self, path: &Path) {
        self.entries.remove(path);
    }

    /// What failed may work now: a file that was still being written, or not allowed to be read.
    pub fn forget_failed(&mut self) {
        self.entries.retain(|_, entry| entry.picture.error.is_none());
    }

    pub fn was_crowded_out(&self, path: &Path) -> bool {
        self.crowded_out.contains(path)
    }

    /// Another picture is wanted, with it others may fit.
    pub fn forgive(&mut self) {
        self.crowded_out.clear();
    }

    pub fn loading(&self) -> usize {
        self.entries.values().filter(|entry| !entry.picture.complete).count()
    }

    fn bytes(&self) -> u64 {
        self.entries.values().map(|entry| entry.picture.bytes()).sum()
    }

    /// Another picture like those here would still fit.
    pub fn has_room(&self) -> bool {
        let largest = self.entries.values().map(|entry| entry.picture.bytes()).max();
        self.bytes() + largest.unwrap_or(0) < self.memory.capacity()
    }

    /// Starts reading the file unless it is here or on its way.
    pub fn load<Msg: Send + 'static>(
        &mut self,
        path: &Path,
        purpose: Purpose,
        message: impl Fn(LoadEvent) -> Msg + Send + 'static,
    ) -> Task<Msg> {
        if self.entries.contains_key(path) {
            return Task::none();
        }
        self.last_ticket += 1;
        let ticket = self.last_ticket;
        let cancel = Cancel::default();
        self.entries.insert(
            path.to_owned(),
            Entry {
                ticket,
                cancel: cancel.clone(),
                modified: loader::modified(path),
                picture: Picture {
                    id: ticket,
                    ..Picture::default()
                },
            },
        );
        let (path, assets, memory): (Arc<Path>, _, _) = (path.into(), self.assets.clone(), self.memory.clone());
        Task::stream(move |sender: Sender<Msg>| {
            let event = |news| {
                message(LoadEvent {
                    path: Arc::clone(&path),
                    ticket,
                    news,
                })
            };
            let ended = loader::caught(|| {
                loader::load(&path, &assets, &memory, purpose, &cancel, |frame| {
                    sender.send(event(News::Frame(Parcel::new(frame))));
                })
            });
            event(match ended {
                Err(LoadError::Postponed) => News::Postponed,
                ended => News::End(ended.map_err(|error| error.to_string().into())),
            })
        })
    }

    /// Takes in what a decoder sent; false for news about a picture that was forgotten since.
    pub fn take(&mut self, event: LoadEvent) -> bool {
        let Some(entry) = self
            .entries
            .get_mut(&*event.path)
            .filter(|entry| entry.ticket == event.ticket)
        else {
            return false;
        };
        match event.news {
            News::Frame(frame) => entry.picture.frames.extend(frame.take()),
            News::End(ended) => {
                entry.picture.complete = true;
                entry.picture.continues = ended == Ok(Extent::Beginning);
                entry.picture.error = ended.err();
            }
            News::Postponed => {
                self.entries.remove(&*event.path);
                self.crowded_out.insert(event.path.to_path_buf());
            }
        }
        true
    }

    /// Forgets the pictures furthest away until the rest fits, and those still being read that are not `near`.
    /// `distance` is 0 for what has to stay.
    pub fn trim(&mut self, near: usize, distance: impl Fn(&Path) -> usize) {
        self.entries
            .retain(|path, entry| !entry.picture.is_waiting() || distance(path) <= near);
        let mut bytes = self.bytes();
        if bytes <= self.memory.capacity() {
            return;
        }
        let mut by_distance: Vec<_> = self.entries.keys().map(|path| (distance(path), path.clone())).collect();
        by_distance.sort_unstable();
        for (distance, path) in by_distance.into_iter().rev() {
            if bytes <= self.memory.capacity() || distance == 0 {
                return;
            }
            if let Some(entry) = self.entries.remove(&path) {
                bytes -= entry.picture.bytes();
                self.crowded_out.insert(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_pictures(capacity: u64, names: &[&str]) -> Pictures {
        let assets = SharedAssets::new();
        let mut pictures = Pictures::new(assets.clone(), capacity);
        for name in names {
            drop(pictures.load(Path::new(name), Purpose::Wanted, |_| ()));
            let tiles = crate::tiles::Tiles::new(
                &assets,
                imagia::Image::from_u8(10, 10, imagia::ColorType::Rgba, vec![0; 400]).unwrap(),
            )
            .unwrap();
            let news = [
                News::Frame(Parcel::new(Frame {
                    tiles: Arc::new(tiles),
                    delay_ms: 1,
                    is_drawing: false,
                })),
                News::End(Ok(Extent::Whole)),
            ];
            for news in news {
                assert!(pictures.take(LoadEvent {
                    path: Path::new(name).into(),
                    ticket: pictures.last_ticket,
                    news,
                }));
            }
        }
        pictures
    }

    #[test]
    fn the_furthest_pictures_go_first_and_the_shown_one_never() {
        let mut pictures = with_pictures(800, &["a", "bb", "ccc", "dddd"]);
        assert!(!pictures.has_room());
        pictures.trim(1, |path| path.as_os_str().len() - 1);
        let mut left: Vec<_> = pictures.entries.keys().cloned().collect();
        left.sort_unstable();
        assert_eq!(left, [Path::new("a"), Path::new("bb")]);
        pictures.memory = Memory::new(0);
        pictures.trim(1, |path| path.as_os_str().len() - 1);
        assert!(pictures.get(Path::new("a")).is_some());
        assert_eq!(pictures.assets.names().len(), 1, "the renderer's store follows");
    }

    #[test]
    fn a_reading_nobody_waits_for_is_cancelled_and_its_late_news_ignored() {
        let mut pictures = with_pictures(800, &[]);
        drop(pictures.load(Path::new("far"), Purpose::Ahead, |_| ()));
        let cancel = pictures.entries[Path::new("far")].cancel.clone();
        let late = LoadEvent {
            path: Path::new("far").into(),
            ticket: pictures.last_ticket,
            news: News::End(Ok(Extent::Whole)),
        };
        pictures.trim(2, |_| 3);
        assert!(cancel.is_cancelled());
        assert!(!pictures.take(late.clone()));
        drop(pictures.load(Path::new("far"), Purpose::Ahead, |_| ()));
        assert!(!pictures.take(late), "an old ticket is not the new reading");
    }

    #[test]
    fn a_postponed_picture_is_read_when_it_is_wanted_after_all() {
        let mut pictures = with_pictures(800, &[]);
        let path = Path::new("large");
        drop(pictures.load(path, Purpose::Ahead, |_| ()));
        assert!(pictures.take(LoadEvent {
            path: path.into(),
            ticket: pictures.last_ticket,
            news: News::Postponed,
        }));
        assert!(pictures.was_crowded_out(path));
        assert!(!pictures.load(path, Purpose::Wanted, |_| ()).is_none());
    }
}
