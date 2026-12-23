//! What the viewer does to the machine besides reading files, replaceable so that tests touch nothing real.

use std::{
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
};

pub type Trash = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;
pub type Launch = Arc<dyn Fn(Command) + Send + Sync>;

#[derive(Clone)]
pub struct Services {
    pub trash: Trash,
    /// Starts a command of the user and does not wait for it.
    pub launch: Launch,
    /// Where the state of the window is kept; `None` keeps nothing.
    pub saved_path: Option<PathBuf>,
}

impl Services {
    /// The machine itself: the trash of the desktop, real processes, the state in `saved_path`.
    pub fn real(saved_path: Option<PathBuf>) -> Self {
        Self {
            trash: Arc::new(|path| trash::delete(path).map_err(|error| error.to_string())),
            launch: Arc::new(launch),
            saved_path,
        }
    }

    /// Nothing happens and nothing is kept.
    pub fn inert() -> Self {
        Self {
            trash: Arc::new(|_| Ok(())),
            launch: Arc::new(|_| {}),
            saved_path: None,
        }
    }
}

/// On a thread of its own: a command may run as long as the viewer, and somebody has to collect its exit status.
fn launch(mut command: Command) {
    let thread = std::thread::Builder::new().name("user-command".to_owned());
    let spawned = thread.spawn(move || match command.status() {
        Ok(status) if status.success() => {}
        Ok(status) => report(&format!("{command:?} ended with {status}")),
        Err(error) => report(&format!("{command:?} did not start: {error}")),
    });
    if let Err(error) = spawned {
        report(&format!("no thread for a command: {error}"));
    }
}

/// One line on stderr; a closed stderr is no reason to stop.
pub fn report(text: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{}: {text}", crate::APP_NAME);
}
