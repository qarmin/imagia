//! The state of the viewer and what every message does to it.

mod input;
mod navigation;
mod showing;
mod title;

use std::{path::PathBuf, sync::Arc, time::Duration};

use zelazo::{
    app::{App, Clock, Element, FileDrop, Key, KeyChord, Task, ViewCx, WindowPlacement},
    assets::SharedAssets,
};

use self::showing::Animation;
pub use self::showing::Shown;
use crate::{
    camera::{Camera, Flight, Scaling},
    config::{Antialias, Config, Saved, Shade},
    drawing::{Drawing, Drawn},
    folder::{Folder, Scan},
    keys::Keymap,
    pictures::{LoadEvent, Pictures},
    playback::{Beat, Playing, Shuffle},
    reel::Reeled,
    services::{Services, report},
    view,
    workers::Errands,
};

pub const BAR_HEIGHT: f32 = 32.0;

#[derive(Clone, Debug)]
pub enum Msg {
    Resized {
        width: f32,
        height: f32,
    },
    Scaled(f32),
    Focused(bool),
    KeyDown(KeyChord),
    KeyUp(Key),
    PointerDown {
        clicks: u8,
    },
    Dragged {
        dx: f32,
        dy: f32,
    },
    /// The pointer moved while the panning key is held.
    PointerMoved {
        x: f32,
        y: f32,
    },
    SecondaryPress,
    SecondaryRelease,
    Zoomed {
        x: f32,
        y: f32,
        factor: f32,
    },
    Files(FileDrop),
    Button(BarButton),
    /// The slider was pressed or dragged at this share of its width.
    Slid(f32),
    Scanned(Arc<Scan>),
    Loaded(LoadEvent),
    Trashed(Result<(), String>),
    /// The next frame of an animation that is too long to be kept.
    Reeled(Reeled),
    Drawn(Drawn),
    PngReady(Result<Arc<Vec<u8>>, String>),
    FlightDue,
    FrameDue,
    PlaybackDue,
    HideNotice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarButton {
    OriginalSize,
    FitBest,
    FitStretch,
    Shade,
    Help,
}

/// What the corner of the picture says about a copy to the clipboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    CopyStarted,
    CopyReady,
    CopyFailed,
}

/// Panning by moving the pointer while a key is down.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KeyPan {
    pub free: bool,
    pub vertical: bool,
    pub horizontal: bool,
    /// Where the pointer was last seen.
    last: Option<(f32, f32)>,
}

impl KeyPan {
    pub fn is_on(&self) -> bool {
        self.free || self.vertical || self.horizontal
    }
}

/// Everything the viewer starts with.
pub struct Start {
    pub clock: Clock,
    pub assets: SharedAssets,
    pub config: Config,
    /// `None` on the first start, which shows the help.
    pub saved: Option<Saved>,
    pub services: Services,
    /// A picture or a folder.
    pub path: Option<PathBuf>,
    /// The most bytes of decoded pictures to keep.
    pub capacity: u64,
}

pub struct Viewer {
    clock: Clock,
    pub(crate) config: Config,
    saved: Saved,
    services: Services,
    errands: Errands,
    pub(crate) keymap: Arc<Keymap>,
    path_at_start: Option<PathBuf>,

    /// In units of layout.
    window: (f32, f32),
    /// Pixels of the screen per unit of layout.
    pub(crate) scale: f32,
    pub(crate) shade: Shade,
    pub(crate) fullscreen: bool,
    pub(crate) help: bool,
    pub(crate) hint: bool,
    pub(crate) notice: Option<Notice>,
    title: String,

    pub(crate) camera: Camera,
    pub(crate) antialias: Antialias,
    flight: Flight,
    flight_at_ms: u64,
    pub(crate) key_pan: KeyPan,

    pub(crate) folder: Folder,
    pictures: Pictures,
    /// The file the user asked for last; on the screen as soon as it is decoded.
    target: Option<PathBuf>,
    /// Steps asked for before the folder was read.
    steps_waiting: i64,
    /// What was open before files were dragged over the window.
    before_hover: Option<Option<PathBuf>>,
    pub(crate) shown: Shown,
    animation: Animation,
    /// Set while an SVG is shown.
    pub(crate) drawing: Option<Drawing>,
    playing: Playing,
    playback: Beat,
    /// The time for the next picture came while the last one was still being decoded.
    playback_late: bool,
    shuffle: Shuffle,
}

impl Viewer {
    pub fn new(start: Start) -> Self {
        let first_start = start.saved.is_none();
        let saved = start.saved.unwrap_or_default();
        let scaling = if saved.image.fit_stretches {
            Scaling::FitStretch
        } else {
            Scaling::FitBest
        };
        Self {
            clock: start.clock,
            keymap: Arc::new(Keymap::new(&start.config.bindings, &start.config.commands)),
            services: start.services,
            errands: Errands::default(),
            path_at_start: start.path,
            window: (0.0, 0.0),
            scale: 1.0,
            shade: start.config.shade(&saved),
            fullscreen: start.config.window.start_fullscreen,
            help: first_start,
            hint: false,
            notice: None,
            title: String::new(),
            camera: Camera::new(scaling),
            antialias: start.config.antialias(&saved),
            flight: Flight::default(),
            flight_at_ms: 0,
            key_pan: KeyPan::default(),
            folder: Folder::default(),
            pictures: Pictures::new(start.assets, start.capacity),
            target: None,
            steps_waiting: 0,
            before_hover: None,
            shown: Shown::Nothing,
            animation: Animation::default(),
            drawing: None,
            playing: Playing::default(),
            playback: Beat::default(),
            playback_late: false,
            shuffle: Shuffle::default(),
            config: start.config,
            saved,
        }
    }

    pub(crate) fn shows_bar(&self) -> bool {
        !self.fullscreen && self.config.window.show_bottom_bar != Some(false)
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn shown(&self) -> &Shown {
        &self.shown
    }

    pub fn camera(&self) -> &Camera {
        &self.camera
    }

    pub fn folder(&self) -> &Folder {
        &self.folder
    }

    /// How many tiles the renderer's store holds.
    pub fn pictures_in_store(&self) -> usize {
        self.pictures.assets().names().len()
    }

    /// The picture area in units of layout.
    pub(crate) fn area(&self) -> (f32, f32) {
        let bar = if self.shows_bar() { BAR_HEIGHT } else { 0.0 };
        (self.window.0, (self.window.1 - bar).max(0.0))
    }

    fn update_area(&mut self) {
        let (width, height) = self.area();
        let scale = f64::from(self.scale);
        self.camera
            .set_area((f64::from(width) * scale).round(), (f64::from(height) * scale).round());
    }

    fn set_scaling(&mut self, scaling: Scaling) {
        self.saved.image.fit_stretches = scaling == Scaling::FitStretch;
        self.camera.set_scaling(scaling);
    }

    fn set_antialias(&mut self, antialias: Antialias) {
        self.antialias = antialias;
        self.saved.image.antialiasing = antialias;
    }

    fn press(&mut self, button: BarButton) -> Task<Msg> {
        match button {
            BarButton::OriginalSize => self.camera.set_original_size(),
            BarButton::FitBest => self.set_scaling(Scaling::FitBest),
            BarButton::FitStretch => self.set_scaling(Scaling::FitStretch),
            BarButton::Help => self.help = !self.help,
            BarButton::Shade => {
                self.shade = self.shade.other();
                self.saved.window.dark = self.shade == Shade::Dark;
                return Task::set_theme(view::theme(self.shade));
            }
        }
        Task::none()
    }

    fn save(&self) {
        let written = self.services.saved_path.as_ref().map(|path| self.saved.write(path));
        if let Some(Err(error)) = written {
            report(&error.to_string());
        }
    }

    fn handle(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Resized { width, height } => {
                self.window = (width, height);
                self.update_area();
                Task::none()
            }
            Msg::Scaled(scale) => {
                self.scale = scale;
                self.update_area();
                Task::none()
            }
            Msg::Focused(true) => self.rescan(),
            Msg::Focused(false) => {
                // The release of a key or a button held now goes to another window.
                self.flight = Flight::default();
                self.key_pan = KeyPan::default();
                self.hint = false;
                Task::cancel_timer(input::FLIGHT_TIMER)
            }
            Msg::KeyDown(chord) => self.key_down(chord),
            Msg::KeyUp(key) => self.key_up(key),
            Msg::PointerDown { clicks } => self.pointer_down(clicks),
            Msg::Dragged { dx, dy } => {
                self.pan(dx, dy);
                Task::none()
            }
            Msg::PointerMoved { x, y } => {
                self.pointer_moved(x, y);
                Task::none()
            }
            Msg::SecondaryPress => {
                self.hint = true;
                Task::none()
            }
            Msg::SecondaryRelease => {
                self.hint = false;
                Task::none()
            }
            Msg::Zoomed { x, y, factor } => {
                self.zoom_at(x, y, factor);
                Task::none()
            }
            Msg::Files(drop) => self.files(drop),
            Msg::Button(button) => self.press(button),
            Msg::Slid(share) => self.slide(share),
            Msg::Scanned(scan) => self.scanned(&scan),
            Msg::Loaded(event) => self.loaded(event),
            Msg::Trashed(result) => {
                if let Err(error) = result {
                    report(&format!("the file was not moved to the trash: {error}"));
                }
                self.rescan()
            }
            Msg::Reeled(reeled) => self.reeled(&reeled),
            Msg::Drawn(drawn) => self.drawn(&drawn),
            Msg::PngReady(result) => self.png_ready(result),
            Msg::FlightDue => self.fly(),
            Msg::FrameDue => self.next_frame(),
            Msg::PlaybackDue => self.playback_due(),
            Msg::HideNotice => {
                self.notice = None;
                Task::none()
            }
        }
    }
}

impl App for Viewer {
    type Msg = Msg;

    fn init(&mut self) -> Task<Msg> {
        let open = match self.path_at_start.take() {
            Some(path) => self.open(&path),
            None => Task::none(),
        };
        Task::batch([Task::set_theme(view::theme(self.shade)), open, self.retitle()])
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        let task = self.handle(msg);
        Task::batch([task, self.sharpen(), self.retitle()])
    }

    fn view(&self, _: &ViewCx) -> Element<Msg> {
        view::window(self)
    }

    fn window_resized(&self, width: f32, height: f32) -> Option<Msg> {
        Some(Msg::Resized { width, height })
    }

    fn window_scaled(&self, scale: f32) -> Option<Msg> {
        Some(Msg::Scaled(scale))
    }

    fn window_focused(&self, focused: bool) -> Option<Msg> {
        Some(Msg::Focused(focused))
    }

    fn on_close(&mut self, window: Option<WindowPlacement>) {
        if let Some(window) = window {
            let saved = &mut self.saved.window;
            (saved.win_w, saved.win_h) = (window.width, window.height);
            (saved.win_x, saved.win_y) = window.position.unwrap_or((saved.win_x, saved.win_y));
            saved.maximized = window.maximized;
        }
        self.save();
        self.errands.finish();
    }
}

fn milliseconds(ms: u64) -> Duration {
    Duration::from_millis(ms)
}
