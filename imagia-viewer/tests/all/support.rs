use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex},
};

use imagia::{ColorType, Image};
use imagia_viewer::{
    app::{Shown, Start, Viewer},
    cli,
    config::{Config, Saved},
    services::Services,
};
use tempfile::TempDir;
use zelazo::{
    app::{Clock, InlineExecutor, Key, Modifiers},
    assets::SharedAssets,
    test::Harness,
};

pub const CAPACITY: u64 = 64 << 20;
pub const RED: [u8; 4] = [220, 30, 30, 255];
pub const BLUE: [u8; 4] = [30, 30, 220, 255];
pub const CLEAR: [u8; 4] = [0, 0, 0, 0];

pub const ALT: Modifiers = Modifiers {
    alt: true,
    ..Modifiers::NONE
};
pub const CTRL: Modifiers = Modifiers {
    ctrl: true,
    ..Modifiers::NONE
};

pub fn png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let pixels = color.repeat((width * height) as usize);
    let image = Image::from_u8(width, height, ColorType::Rgba, pixels).unwrap();
    image.to_png().unwrap()
}

pub fn corpus(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/corpus").join(name)).unwrap()
}

/// A folder of files and a viewer of them; the trash and the commands only write down what they were given.
pub struct Desk {
    pub dir: TempDir,
    pub launched: Arc<Mutex<Vec<String>>>,
}

impl Desk {
    pub fn new(files: &[(&str, Vec<u8>)]) -> Self {
        let desk = Self {
            dir: tempfile::tempdir().unwrap(),
            launched: Arc::default(),
        };
        for (name, bytes) in files {
            desk.write(name, bytes);
        }
        desk
    }

    /// Red and blue pictures by turns.
    pub fn with_pictures(names: &[&str]) -> Self {
        let colors = [RED, BLUE].into_iter().cycle();
        let files: Vec<_> = names
            .iter()
            .zip(colors)
            .map(|(name, color)| (*name, png(100, 50, color)))
            .collect();
        Self::new(&files)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    pub fn write(&self, name: &str, bytes: &[u8]) {
        fs::write(self.path(name), bytes).unwrap();
    }

    pub fn start(&self, config: &str, path: Option<PathBuf>) -> Start {
        let launched = Arc::clone(&self.launched);
        Start {
            clock: Clock::default(),
            assets: SharedAssets::new(),
            config: toml::from_str::<Config>(config).unwrap(),
            saved: Some(Saved::default()),
            services: Services {
                trash: Arc::new(|path| fs::remove_file(path).map_err(|error| error.to_string())),
                launch: Arc::new(move |command: Command| {
                    let words = std::iter::once(command.get_program()).chain(command.get_args());
                    let words: Vec<_> = words.map(|word| word.to_string_lossy().into_owned()).collect();
                    launched.lock().unwrap().push(words.join(" "));
                }),
                saved_path: Some(self.path("state/cache.toml")),
            },
            path,
            capacity: CAPACITY,
        }
    }

    pub fn open_with(&self, config: &str, name: &str) -> Harness<Viewer> {
        view(self.start(config, Some(self.path(name))))
    }

    pub fn open(&self, name: &str) -> Harness<Viewer> {
        self.open_with("", name)
    }
}

pub fn view(start: Start) -> Harness<Viewer> {
    let mut h = cli::harness(start, Box::new(InlineExecutor::new())).size(580, 558);
    h.display_list().unwrap();
    h.settle();
    h
}

pub fn shown_name(h: &Harness<Viewer>) -> String {
    match h.app().shown() {
        Shown::Nothing => "nothing".to_owned(),
        Shown::Failed { path, .. } => format!("failed {}", name(path)),
        Shown::Picture { path, .. } => name(path),
    }
}

fn name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

pub fn press(h: &mut Harness<Viewer>, key: Key) {
    chord(h, key, Modifiers::NONE);
}

/// Down and up again.
pub fn chord(h: &mut Harness<Viewer>, key: Key, modifiers: Modifiers) {
    h.press_key(key, modifiers).unwrap();
    h.release_key(key, modifiers).unwrap();
    h.settle();
}

/// The colour of a pixel of the window.
pub fn pixel(h: &mut Harness<Viewer>, x: u32, y: u32) -> [u8; 4] {
    let frame = imagia::decode(&h.png().unwrap()).unwrap();
    let at = ((y * frame.width() + x) * 4) as usize;
    let pixels = frame.into_rgba8();
    pixels[at..at + 4].try_into().unwrap()
}
