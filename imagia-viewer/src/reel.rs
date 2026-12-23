//! The rest of an animation that is too long to be kept: decoded again in every round, a few frames ahead.

use std::{
    collections::VecDeque,
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use imagia::FrameIter;
use zelazo::{app::Task, assets::SharedAssets};

use crate::{
    loader::{self, Cancel, Frame, LoadError},
    memory::Memory,
    parcel::Parcel,
    services::report,
};

/// Frames decoded before they are due.
const AHEAD: usize = 2;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub enum Turn {
    Frame(Frame),
    /// The animation begins again with the frames that are kept.
    RoundEnds,
}

/// What a worker sends; `reel` tells it from what an older reel had asked for.
#[derive(Clone, Debug)]
pub struct Reeled {
    reel: u64,
    /// `None` when the file cannot be read any more.
    turn: Parcel<Option<Turn>>,
}

struct Source {
    path: Arc<Path>,
    assets: SharedAssets,
    memory: Memory,
    /// How many frames are kept elsewhere.
    kept: usize,
    cancel: Cancel,
    frames: Option<FrameIter>,
}

impl Source {
    /// Decodes the next frame that is not kept.
    fn turn(&mut self) -> Result<Turn, LoadError> {
        let frames = match &mut self.frames {
            Some(frames) => frames,
            closed => {
                let frames = closed.insert(loader::frames(&self.path, &self.memory)?);
                for _ in 0..self.kept {
                    if self.cancel.is_cancelled() || frames.next().is_none() {
                        break;
                    }
                }
                frames
            }
        };
        if let Some(Ok(frame)) = frames.next() {
            return Frame::new(&self.assets, frame.image, frame.delay_ms).map(Turn::Frame);
        }
        self.frames = None;
        Ok(Turn::RoundEnds)
    }
}

pub struct Reel {
    id: u64,
    source: Arc<Mutex<Source>>,
    cancel: Cancel,
    ready: VecDeque<Turn>,
    is_asked: bool,
    is_broken: bool,
}

impl Drop for Reel {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Reel {
    pub fn new(path: &Path, assets: &SharedAssets, memory: &Memory, kept: usize) -> Self {
        let cancel = Cancel::default();
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            source: Arc::new(Mutex::new(Source {
                path: path.into(),
                assets: assets.clone(),
                memory: memory.clone(),
                kept,
                cancel: cancel.clone(),
                frames: None,
            })),
            cancel,
            ready: VecDeque::new(),
            is_asked: false,
            is_broken: false,
        }
    }

    /// Has the next frame decoded, unless enough of them are ready.
    pub fn wind<Msg: Send + 'static>(&mut self, message: impl FnOnce(Reeled) -> Msg + Send + 'static) -> Task<Msg> {
        if self.is_asked || self.is_broken || self.ready.len() >= AHEAD {
            return Task::none();
        }
        self.is_asked = true;
        let (reel, source) = (self.id, Arc::clone(&self.source));
        Task::run(move || {
            let turn = loader::caught(|| source.lock().unwrap_or_else(PoisonError::into_inner).turn());
            let turn = turn.inspect_err(|error| report(&format!("the animation is not played to its end: {error}")));
            message(Reeled {
                reel,
                turn: Parcel::new(turn.ok()),
            })
        })
    }

    /// False for what an older reel had asked for.
    pub fn take_in(&mut self, reeled: &Reeled) -> bool {
        if reeled.reel != self.id {
            return false;
        }
        self.is_asked = false;
        let turn = reeled.turn.take().flatten();
        self.is_broken = turn.is_none();
        self.ready.extend(turn);
        true
    }

    /// What comes next, if it is decoded.
    pub fn advance(&mut self) -> Option<Turn> {
        let next = self.ready.pop_front();
        next.or_else(|| self.is_broken.then_some(Turn::RoundEnds))
    }
}
