//! A panic leaves its message and backtrace in a file besides stderr, which a window started from a desktop has not.

use std::{backtrace::Backtrace, fs, io::Write, panic, path::PathBuf};

use crate::APP_NAME;

const FILE_NAME: &str = "panic.txt";

pub fn path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join(APP_NAME).join(FILE_NAME))
}

pub fn install() {
    let print = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        print(info);
        let Some(path) = path() else { return };
        let written = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| {
            let mut file = fs::OpenOptions::new().create(true).append(true).open(&path)?;
            writeln!(file, "{info}\n{}\n", Backtrace::force_capture())
        });
        if written.is_ok() {
            let _ = writeln!(std::io::stderr(), "the panic was written to {}", path.display());
        }
    }));
}
