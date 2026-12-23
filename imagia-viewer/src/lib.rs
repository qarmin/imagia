//! Fast and minimal image viewer: one picture, the folder it lies in, the keys and the mouse. Behaves as emulsion does.

pub mod app;
pub mod camera;
pub mod cli;
pub mod config;
pub mod drawing;
pub mod folder;
pub mod icons;
pub mod keys;
pub mod loader;
pub mod memory;
pub mod panic_log;
pub mod parcel;
pub mod pictures;
pub mod playback;
pub mod reel;
pub mod services;
pub mod tiles;
pub mod view;
pub mod workers;

pub const APP_NAME: &str = "imagia-viewer";
