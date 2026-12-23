//! The pictures of a folder in the order they are walked through.

use std::{
    cmp::Ordering,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use lexical_sort::iter::iterate_lexical;

use crate::loader;

fn by_name(a: &Path, b: &Path) -> Ordering {
    let name = |path: &Path| {
        path.file_name()
            .unwrap_or(OsStr::new(""))
            .to_string_lossy()
            .into_owned()
    };
    natural_cmp(&name(a), &name(b)).then_with(|| a.cmp(b))
}

/// The order of `lexical_sort::natural_lexical_cmp`, which overflows on numbers of 20 digits.
fn natural_cmp(a: &str, b: &str) -> Ordering {
    let is_digit = |c: &char| c.is_ascii_digit();
    let (mut a, mut b) = (iterate_lexical(a).peekable(), iterate_lexical(b).peekable());
    loop {
        if a.peek().is_some_and(is_digit) && b.peek().is_some_and(is_digit) {
            // Of two numbers the one with more digits is larger, else the first digit that differs decides.
            let mut numbers = Ordering::Equal;
            while let Some(order) = match (a.next_if(is_digit), b.next_if(is_digit)) {
                (Some(digit), Some(other)) => Some(digit.cmp(&other)),
                (None, None) => None,
                (digit, other) => return digit.cmp(&other),
            } {
                numbers = numbers.then(order);
            }
            if numbers.is_ne() {
                return numbers;
            }
        }
        match (a.next(), b.next()) {
            (None, None) => return Ordering::Equal,
            (letter, other) if letter == other => {}
            (letter, other) => {
                let key = |c: Option<char>| c.map(|c| (c.is_alphanumeric(), c));
                return key(letter).cmp(&key(other));
            }
        }
    }
}

/// What to look at on the disk.
#[derive(Clone, Debug, Default)]
pub struct ScanRequest {
    pub folder: PathBuf,
    /// The picture on the screen or on its way to it.
    pub current: Option<PathBuf>,
    /// The pictures in memory and when their files had been changed.
    pub known: Vec<(PathBuf, Option<SystemTime>)>,
}

#[derive(Debug)]
pub struct Scan {
    pub folder: PathBuf,
    pub files: Vec<PathBuf>,
    /// The current picture is no longer on the disk.
    pub current_gone: bool,
    /// Files changed since they were read.
    pub changed: Vec<PathBuf>,
    pub error: Option<io::Error>,
}

/// Reads the folder; on a worker thread, a folder on a slow disk takes its time.
pub fn scan(request: &ScanRequest) -> Scan {
    let (files, error) = match pictures_in(&request.folder) {
        Ok(files) => (files, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    let changed = request.known.iter();
    let changed = changed.filter(|(path, modified)| loader::modified(path) != *modified);
    Scan {
        folder: request.folder.clone(),
        files,
        current_gone: request.current.as_ref().is_some_and(|path| !path.exists()),
        changed: changed.map(|(path, _)| path.clone()).collect(),
        error,
    }
}

fn pictures_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file() || kind.is_symlink()))
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && loader::is_picture(path))
        .collect();
    files.sort_by(|a, b| by_name(a, b));
    Ok(files)
}

#[derive(Clone, Debug, Default)]
pub struct Folder {
    path: PathBuf,
    files: Arc<[PathBuf]>,
    /// The files are those of `path`; false until the first scan of a folder ends.
    ready: bool,
}

impl Folder {
    /// A folder nothing is known about yet; the same folder keeps its files.
    pub fn change_to(&mut self, path: &Path) {
        if self.path != path {
            *self = Self {
                path: path.to_owned(),
                ..Self::default()
            };
        }
    }

    pub fn set_files(&mut self, files: Vec<PathBuf>) {
        self.files = files.into();
        self.ready = true;
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&PathBuf> {
        self.files.get(index)
    }

    pub fn index_of(&self, path: &Path) -> Option<usize> {
        let index = self.files.binary_search_by(|file| by_name(file, path)).ok()?;
        (self.files.get(index)? == path).then_some(index)
    }

    /// The picture `steps` after `path` (before it when negative), round the ends. A file that is not listed counts as
    /// lying between its neighbours by name.
    pub fn step(&self, path: Option<&Path>, steps: i64) -> Option<&PathBuf> {
        let count = i64::try_from(self.files.len()).ok().filter(|count| *count > 0)?;
        let place = path.map_or(Err(0), |path| self.files.binary_search_by(|file| by_name(file, path)));
        let target = match place {
            Ok(index) => index as i64 + steps,
            Err(following) => following as i64 + if steps > 0 { steps - 1 } else { steps },
        };
        self.files.get(usize::try_from(target.rem_euclid(count)).ok()?)
    }

    /// Steps between two listed files, the shorter way round.
    pub fn distance(&self, a: usize, b: usize) -> usize {
        let direct = a.abs_diff(b);
        direct.min(self.files.len().saturating_sub(direct))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(names: &[&str]) -> Folder {
        let mut folder = Folder::default();
        folder.set_files(names.iter().map(PathBuf::from).collect());
        folder
    }

    #[test]
    fn a_scan_lists_pictures_in_natural_order_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["img10.png", "img2.png", "IMG1.JPG", "notes.txt"] {
            fs::write(dir.path().join(name), "x").unwrap();
        }
        fs::write(dir.path().join("nameless"), b"GIF89a......").unwrap();
        fs::create_dir(dir.path().join("folder.png")).unwrap();
        #[cfg(unix)]
        for (name, target) in [("device.png", "/dev/zero"), ("dangling.png", "gone.png")] {
            std::os::unix::fs::symlink(target, dir.path().join(name)).unwrap();
        }
        let scan = scan(&ScanRequest {
            folder: dir.path().to_owned(),
            current: Some(dir.path().join("gone.png")),
            known: vec![(dir.path().join("img2.png"), None)],
        });
        let names: Vec<_> = scan
            .files
            .iter()
            .map(|p| p.file_name().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(names, ["IMG1.JPG", "img2.png", "img10.png", "nameless"]);
        assert!(scan.current_gone && scan.error.is_none());
        assert_eq!(scan.changed, [dir.path().join("img2.png")]);
    }

    #[test]
    fn names_are_ordered_as_by_emulsion_and_numbers_may_be_of_any_length() {
        let parts = [
            "",
            "7",
            "07",
            "12",
            "120",
            "a",
            "B",
            "-",
            " ",
            "\u{17c}",
            "\u{bd}",
            "\u{1f600}",
            "_",
            "9a",
        ];
        let names: Vec<_> = parts
            .iter()
            .flat_map(|a| parts.iter().map(move |b| format!("{a}{b}")))
            .collect();
        for a in &names {
            for b in &names {
                let ours = natural_cmp(a, b).then_with(|| a.cmp(b));
                assert_eq!(ours, lexical_sort::natural_lexical_cmp(a, b), "{a:?} {b:?}");
            }
        }
        let (smaller, larger) = ("img18446744073709551616.png", "img18446744073709551617.png");
        assert_eq!(natural_cmp(smaller, larger), Ordering::Less);
        assert_eq!(natural_cmp("img9.png", smaller), Ordering::Less);
    }

    #[test]
    fn a_missing_folder_is_an_error_with_no_files() {
        let scan = scan(&ScanRequest {
            folder: PathBuf::from("/nowhere/at/all"),
            ..ScanRequest::default()
        });
        assert!(scan.files.is_empty() && scan.error.is_some());
    }

    #[test]
    fn steps_go_round_the_ends() {
        let folder = folder(&["1", "2", "3"]);
        let step = |from: &str, steps| folder.step(Some(Path::new(from)), steps).unwrap().to_str().unwrap();
        assert_eq!(step("3", 1), "1");
        assert_eq!(step("1", -1), "3");
        assert_eq!(step("1", 7), "2");
        assert_eq!(folder.distance(0, 2), 1);
    }

    #[test]
    fn a_file_that_is_not_listed_has_neighbours_and_an_empty_folder_none() {
        let listed = folder(&["1", "3"]);
        let step = |steps| listed.step(Some(Path::new("2")), steps).unwrap().to_str().unwrap();
        assert_eq!((step(1), step(-1), step(0)), ("3", "1", "3"));
        assert_eq!(listed.index_of(Path::new("2")), None);
        assert_eq!(folder(&[]).step(Some(Path::new("2")), 1), None);
        assert_eq!(folder(&[]).step(None, -1), None);
    }
}
