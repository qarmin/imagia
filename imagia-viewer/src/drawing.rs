//! An SVG that is enlarged, drawn again at the zoom: the part in the window with a margin to pan in, not the whole.

use std::{
    path::Path,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use imagia::SvgTree;
use zelazo::{app::Task, assets::SharedAssets};

use crate::{
    camera::{Camera, Placement},
    loader::{self, Cancel, LoadError},
    memory::Memory,
    parcel::Parcel,
    services::report,
    tiles::Tiles,
};

/// The margin on each side as a share of the picture area.
const MARGIN: f64 = 0.25;

static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// A part of the drawing and the size of the whole at which it is drawn, in pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cutting {
    /// From the top left of the drawing.
    part: Placement,
    whole: (f64, f64),
}

impl Cutting {
    fn new(camera: &Camera, margin: f64) -> Option<Self> {
        let placement = camera.placement()?;
        Some(Self {
            part: camera.part_in_area(margin)?,
            whole: (placement.width, placement.height),
        })
    }

    /// Where it lies in the area when the camera has moved on.
    fn placement(&self, camera: &Camera) -> Option<Placement> {
        let whole = camera.placement()?;
        let (across, down) = (whole.width / self.whole.0, whole.height / self.whole.1);
        Some(Placement {
            x: self.part.x.mul_add(across, whole.x),
            y: self.part.y.mul_add(down, whole.y),
            width: self.part.width * across,
            height: self.part.height * down,
        })
    }

    /// Everything the camera sees of the drawing lies in it.
    fn covers(&self, camera: &Camera) -> bool {
        // Less than a pixel is only the rounding of the placement.
        const TOLERANCE: f64 = 1.0;
        let (Some(whole), Some(seen), Some(drawn)) =
            (camera.placement(), camera.part_in_area(0.0), self.placement(camera))
        else {
            return false;
        };
        let (left, top) = (whole.x + seen.x, whole.y + seen.y);
        drawn.x <= left + TOLERANCE
            && drawn.y <= top + TOLERANCE
            && drawn.x + drawn.width >= left + seen.width - TOLERANCE
            && drawn.y + drawn.height >= top + seen.height - TOLERANCE
    }

    fn is_as_sharp_as_the_screen(&self, camera: &Camera) -> bool {
        camera
            .placement()
            .is_some_and(|whole| (whole.width, whole.height) == self.whole)
    }
}

#[derive(Clone, Debug)]
struct Detail {
    cutting: Cutting,
    tiles: Arc<Tiles>,
}

/// What a worker sends; `drawing` tells it from what was asked for by an older one.
#[derive(Clone, Debug)]
pub struct Drawn {
    drawing: u64,
    /// `None` when it cannot be drawn.
    detail: Parcel<Option<Detail>>,
}

struct Source {
    path: Arc<Path>,
    assets: SharedAssets,
    memory: Memory,
    cancel: Cancel,
    tree: Option<SvgTree>,
}

impl Source {
    fn draw(&mut self, cutting: Cutting, picture: (u32, u32)) -> Result<Option<Detail>, LoadError> {
        let part = cutting.part;
        let (width, height) = (part.width as u32, part.height as u32);
        let pixels = u64::from(width) * u64::from(height);
        let Some(_reservation) = self.memory.reserve(pixels, &self.cancel) else {
            return Ok(None);
        };
        let tree = match &mut self.tree {
            Some(tree) => tree,
            unread => unread.insert(loader::svg_tree(&self.path, &self.memory)?),
        };
        let across = cutting.whole.0 / f64::from(picture.0);
        let down = cutting.whole.1 / f64::from(picture.1);
        let transform = [across, 0.0, 0.0, down, -part.x, -part.y].map(|value| value as f32);
        let image = tree.render_with(width, height, transform)?;
        let tiles = Tiles::new(&self.assets, image).ok_or(LoadError::Empty)?;
        Ok(Some(Detail {
            cutting,
            tiles: Arc::new(tiles),
        }))
    }
}

pub struct Drawing {
    id: u64,
    /// The size at 1:1.
    picture: (u32, u32),
    source: Arc<Mutex<Source>>,
    cancel: Cancel,
    detail: Option<Detail>,
    is_asked: bool,
    is_broken: bool,
}

impl Drop for Drawing {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Drawing {
    pub fn new(path: &Path, assets: &SharedAssets, memory: &Memory, picture: (u32, u32)) -> Self {
        let cancel = Cancel::default();
        Self {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            picture,
            source: Arc::new(Mutex::new(Source {
                path: path.into(),
                assets: assets.clone(),
                memory: memory.clone(),
                cancel: cancel.clone(),
                tree: None,
            })),
            cancel,
            detail: None,
            is_asked: false,
            is_broken: false,
        }
    }

    /// Has what the camera sees drawn, unless it is there already. One at a time: while the zoom moves, the next one is
    /// drawn for where the camera is when the last one is done.
    pub fn sharpen<Msg: Send + 'static>(
        &mut self,
        camera: &Camera,
        message: impl FnOnce(Drawn) -> Msg + Send + 'static,
    ) -> Task<Msg> {
        if camera.zoom() <= 1.0 {
            self.detail = None;
            return Task::none();
        }
        let is_there = self
            .detail
            .as_ref()
            .is_some_and(|detail| detail.cutting.is_as_sharp_as_the_screen(camera) && detail.cutting.covers(camera));
        if self.is_asked || self.is_broken || is_there {
            return Task::none();
        }
        let Some(cutting) = Cutting::new(camera, MARGIN) else {
            return Task::none();
        };
        self.is_asked = true;
        let (drawing, picture, source) = (self.id, self.picture, Arc::clone(&self.source));
        Task::run(move || {
            let detail = loader::caught(|| {
                let mut source = source.lock().unwrap_or_else(PoisonError::into_inner);
                source.draw(cutting, picture)
            });
            let detail = detail.inspect_err(|error| report(&format!("the drawing stays unsharp: {error}")));
            message(Drawn {
                drawing,
                detail: Parcel::new(detail.ok().flatten()),
            })
        })
    }

    /// False for what was asked for by an older drawing.
    pub fn take_in(&mut self, drawn: &Drawn) -> bool {
        if drawn.drawing != self.id {
            return false;
        }
        self.is_asked = false;
        self.detail = drawn.detail.take().flatten();
        self.is_broken = self.detail.is_none();
        true
    }

    /// The part drawn last and where it lies now, if nothing the camera sees is missing in it.
    pub fn detail(&self, camera: &Camera) -> Option<(&Tiles, Placement)> {
        let detail = self.detail.as_ref().filter(|detail| detail.cutting.covers(camera))?;
        Some((&detail.tiles, detail.cutting.placement(camera)?))
    }
}
