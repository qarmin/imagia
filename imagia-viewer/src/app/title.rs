use std::path::{Component, Path, PathBuf};

use zelazo::app::Task;

use super::{Msg, Shown, Viewer};

const PROGRAM: &str = " : I M A G I A";

/// The name of the file with up to `folders` of the folders it lies in.
fn shortened(path: &Path, folders: u32) -> String {
    let count = path.components().count();
    let kept = usize::try_from(folders).unwrap_or(usize::MAX).saturating_add(1);
    let below_root = path
        .components()
        .filter(|part| matches!(part, Component::Normal(_)))
        .count();
    if kept >= below_root {
        let whole = path.to_string_lossy();
        return whole.strip_prefix(r"\\?\").unwrap_or(&whole).to_owned();
    }
    let tail: PathBuf = path.components().skip(count - kept).collect();
    tail.to_string_lossy().into_owned()
}

impl Viewer {
    fn wanted_title(&self) -> String {
        let config = &self.config.title;
        let short = |path: &Path| match config.displayed_folders {
            0 => path
                .file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned(),
            folders => shortened(path, folders),
        };
        let name = match &self.shown {
            Shown::Nothing => "[ none ]".to_owned(),
            Shown::Failed { path, .. } => format!("[ FAILED TO OPEN ] {}", short(path)),
            Shown::Picture { path, .. } => short(path),
        };
        let program = if config.show_program_name { PROGRAM } else { "" };
        format!("{name}{}{program}", self.playing.title())
    }

    pub(super) fn retitle(&mut self) -> Task<Msg> {
        let title = self.wanted_title();
        if title == self.title {
            return Task::none();
        }
        self.title.clone_from(&title);
        Task::set_title(title)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn folders_are_shown_from_the_nearest_up_to_the_root() {
        let path = Path::new("/a/b/c.png");
        assert_eq!(shortened(path, 1), "b/c.png");
        assert_eq!(shortened(path, 2), "/a/b/c.png");
        assert_eq!(shortened(path, u32::MAX), "/a/b/c.png");
    }
}
