//! The two files of the viewer, in the formats of emulsion: `cfg.toml` belongs to the user and is only read,
//! `cache.toml` keeps the window and the last choices and is written when the viewer closes.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::APP_NAME;

const CONFIG_FILE: &str = "cfg.toml";
const SAVED_FILE: &str = "cache.toml";
const IMAGE_VARIABLE: &str = "${img}";
const FOLDER_VARIABLE: &str = "${folder}";

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("{0} cannot be read: {1}")]
    Read(PathBuf, io::Error),
    #[error("{0} cannot be written: {1}")]
    Write(PathBuf, io::Error),
    #[error("{0} is not understood: {1}")]
    Parse(PathBuf, toml::de::Error),
    #[error("the state cannot be written as TOML: {0}")]
    Format(#[from] toml::ser::Error),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shade {
    #[default]
    Light,
    Dark,
}

impl Shade {
    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Antialias {
    /// Smooth until the pixels of the picture are large enough to be looked at.
    #[default]
    Auto,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntialiasAtStart {
    #[default]
    Auto,
    Always,
    Never,
    /// As it was when the viewer closed.
    Previous,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub bindings: BTreeMap<String, Vec<String>>,
    pub commands: Vec<UserCommand>,
    pub title: TitleConfig,
    pub image: ImageConfig,
    pub window: WindowConfig,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct UserCommand {
    pub input: Vec<String>,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub envs: Vec<Variable>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Variable {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct TitleConfig {
    pub displayed_folders: u32,
    pub show_program_name: bool,
}

impl Default for TitleConfig {
    fn default() -> Self {
        Self {
            displayed_folders: 0,
            show_program_name: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ImageConfig {
    pub antialiasing: AntialiasAtStart,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct WindowConfig {
    pub start_fullscreen: bool,
    pub start_maximized: Option<bool>,
    pub show_bottom_bar: Option<bool>,
    pub theme: Option<Shade>,
    pub use_last_window_area: Option<bool>,
    pub win_w: Option<u32>,
    pub win_h: Option<u32>,
    pub win_x: Option<i32>,
    pub win_y: Option<i32>,
}

/// The state that outlives the window.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub window: SavedWindow,
    pub image: SavedImage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedWindow {
    pub dark: bool,
    pub win_w: u32,
    pub win_h: u32,
    pub win_x: i32,
    pub win_y: i32,
    pub maximized: bool,
}

impl Default for SavedWindow {
    fn default() -> Self {
        Self {
            dark: false,
            win_w: 580,
            win_h: 558,
            win_x: 64,
            win_y: 64,
            maximized: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedImage {
    pub fit_stretches: bool,
    pub antialiasing: Antialias,
}

fn read<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, FileError> {
    match fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text)
            .map(Some)
            .map_err(|error| FileError::Parse(path.to_owned(), error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(FileError::Read(path.to_owned(), error)),
    }
}

pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(APP_NAME).join(CONFIG_FILE))
}

pub fn saved_path() -> Option<PathBuf> {
    dirs::cache_dir().map(|dir| dir.join(APP_NAME).join(SAVED_FILE))
}

impl Config {
    /// `None` when there is no such file.
    pub fn read(path: &Path) -> Result<Option<Self>, FileError> {
        read(path)
    }

    pub fn antialias(&self, saved: &Saved) -> Antialias {
        match self.image.antialiasing {
            AntialiasAtStart::Auto => Antialias::Auto,
            AntialiasAtStart::Always => Antialias::Always,
            AntialiasAtStart::Never => Antialias::Never,
            AntialiasAtStart::Previous => saved.image.antialiasing,
        }
    }

    pub fn shade(&self, saved: &Saved) -> Shade {
        let last = if saved.window.dark { Shade::Dark } else { Shade::Light };
        self.window.theme.unwrap_or(last)
    }

    /// Where the window opens: as it was closed, unless the configuration places it.
    pub fn window_area(&self, saved: &Saved) -> SavedWindow {
        let mut area = saved.window.clone();
        if self.window.use_last_window_area == Some(false) {
            let default = SavedWindow::default();
            area.win_w = self.window.win_w.unwrap_or(default.win_w);
            area.win_h = self.window.win_h.unwrap_or(default.win_h);
            area.win_x = self.window.win_x.unwrap_or(default.win_x);
            area.win_y = self.window.win_y.unwrap_or(default.win_y);
        }
        area.win_w = area.win_w.max(1);
        area.win_h = area.win_h.max(1);
        area.maximized = self.window.start_maximized.unwrap_or(area.maximized);
        area
    }
}

impl Saved {
    /// `None` when there is no such file: the first start.
    pub fn read(path: &Path) -> Result<Option<Self>, FileError> {
        read(path)
    }

    /// Written aside and renamed, so that a crash or a full disk leaves the old file.
    pub fn write(&self, path: &Path) -> Result<(), FileError> {
        let text = toml::to_string(self)?;
        let aside = path.with_extension("tmp");
        path.parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&aside, text))
            .and_then(|()| fs::rename(&aside, path))
            .map_err(|error| FileError::Write(path.to_owned(), error))
    }
}

impl UserCommand {
    pub fn command(&self, image: &Path) -> Command {
        let folder = image.parent().unwrap_or_else(|| Path::new(""));
        let mut command = Command::new(&self.program);
        command.args(self.args.iter().map(|arg| substitute(arg, image, folder)));
        command.envs(self.envs.iter().map(|variable| (&variable.name, &variable.value)));
        command
    }
}

/// Keeps paths as the system spells them, so a name that is not UTF-8 reaches the program whole.
fn substitute(argument: &str, image: &Path, folder: &Path) -> OsString {
    let mut result = OsString::new();
    let mut rest = argument;
    loop {
        let next = [(IMAGE_VARIABLE, image), (FOLDER_VARIABLE, folder)]
            .into_iter()
            .filter_map(|(name, value)| rest.split_once(name).map(|(before, after)| (before, value, after)))
            .min_by_key(|(before, ..)| before.len());
        let Some((before, value, after)) = next else {
            result.push(rest);
            return result;
        };
        result.push(before);
        result.push(value);
        rest = after;
    }
}

#[cfg(test)]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "variables of the user's commands"
)]
mod tests {
    use super::*;

    #[test]
    fn a_configuration_of_emulsion_is_read() {
        let config: Config = toml::from_str(
            r#"
            [bindings]
            img_next = ["N"]
            [[commands]]
            input = ["Ctrl+E"]
            program = "gimp"
            args = ["${img}"]
            envs = [{ name = "A", value = "b" }]
            [updates]
            check_updates = false
            [title]
            displayed_folders = 2
            [image]
            antialiasing = "previous"
            [window]
            start_maximized = true
            theme = "dark"
            "#,
        )
        .unwrap();
        assert_eq!(config.bindings["img_next"], ["N"]);
        assert_eq!(config.commands[0].program, "gimp");
        assert_eq!(config.title.displayed_folders, 2);
        assert!(config.title.show_program_name);
        assert_eq!(config.shade(&Saved::default()), Shade::Dark);
        assert!(config.window_area(&Saved::default()).maximized);
        let saved = Saved {
            image: SavedImage {
                antialiasing: Antialias::Never,
                ..SavedImage::default()
            },
            ..Saved::default()
        };
        assert_eq!(config.antialias(&saved), Antialias::Never);
    }

    #[test]
    fn the_state_survives_a_round_trip_and_a_missing_file_is_the_first_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("deep").join(SAVED_FILE);
        assert_eq!(Saved::read(&path).unwrap(), None);
        let mut saved = Saved::default();
        saved.window.dark = true;
        saved.window.win_x = -20;
        saved.write(&path).unwrap();
        assert_eq!(Saved::read(&path).unwrap(), Some(saved));
    }

    #[test]
    fn a_broken_file_is_an_error_and_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE);
        fs::write(&path, "window = 3").unwrap();
        assert!(matches!(Config::read(&path), Err(FileError::Parse(..))));
    }

    #[test]
    fn a_command_gets_the_picture_and_its_folder() {
        let image = Path::new("/a b/c.png");
        let folder = Path::new("/a b");
        assert_eq!(substitute("${folder}/x-${img}!", image, folder), "/a b/x-/a b/c.png!");
        assert_eq!(substitute("plain", image, folder), "plain");
        assert_eq!(
            substitute("${img}", Path::new("/${folder}.png"), folder),
            "/${folder}.png"
        );
    }
}
