//! Files that an SVG refers to (`image`, `feImage`), read from a directory the caller names.

use std::{
    io::Read,
    path::{Component, Path, PathBuf},
    sync::Mutex,
};

const MAX_FILE_BYTES: u64 = 1 << 27;
const URL_FILE_SCHEME: &str = "file://";
const URL_FRAGMENT: char = '#';
const URL_QUERY: char = '?';

static INTERNED: Mutex<Vec<&'static Path>> = Mutex::new(Vec::new());

/// A copy of `dir` that lives for the rest of the process, one per distinct directory.
pub(crate) fn intern(dir: &Path) -> &'static Path {
    let mut all = INTERNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = all.iter().find(|known| **known == dir) {
        return found;
    }
    let leaked: &'static Path = Box::leak(dir.to_path_buf().into_boxed_path());
    all.push(leaked);
    leaked
}

/// The file `href` names relative to `base`; `None` for other URL schemes, paths that leave `base` and files that
/// cannot be read.
pub(super) fn load(base: &Path, href: &str) -> Option<Vec<u8>> {
    let path = relative_path(href)?;
    let base = base.canonicalize().ok()?;
    let full = base.join(path).canonicalize().ok()?;
    if !full.starts_with(&base) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(full)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_FILE_BYTES).then_some(bytes)
}

fn relative_path(href: &str) -> Option<PathBuf> {
    let href = href.strip_prefix(URL_FILE_SCHEME).unwrap_or(href);
    let href = href.split([URL_FRAGMENT, URL_QUERY]).next()?;
    if has_scheme(href) {
        return None;
    }
    let decoded = String::from_utf8(super::image::percent(href)).ok()?;
    let path = PathBuf::from(decoded);
    let plain = path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    (plain && !path.as_os_str().is_empty()).then_some(path)
}

/// `scheme:` before the first slash; a single letter is a Windows drive and counts as a scheme too, since
/// absolute paths are refused anyway.
fn has_scheme(href: &str) -> bool {
    href.split('/').next().is_some_and(|first| first.contains(':'))
}

#[cfg(test)]
mod tests {
    use super::relative_path;

    #[test]
    fn only_plain_relative_paths_are_accepted() {
        assert!(relative_path("a/b.png").is_some());
        assert!(relative_path("./a%20b.png#x").is_some());
        for refused in [
            "../a.png",
            "/etc/passwd",
            "http://x/a.png",
            "C:/a.png",
            "a/../../b.png",
            "",
        ] {
            assert!(relative_path(refused).is_none(), "{refused}");
        }
    }
}
