/// Settings of the SVG renderer that are not part of the document.
///
/// Each value is a default the document can still override with its own properties, except `stylesheet`, which is applied after the CSS of the file (so it wins at equal specificity; `!important` wins always).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SvgOptions {
    /// Languages `systemLanguage` is matched against, `en` when empty. An entry such as `de-AT` matches `de` and `de-AT`.
    pub languages: Vec<String>,
    /// Draw shapes without anti-aliasing (like `shape-rendering: crispEdges`) unless the document says otherwise.
    pub aliased_shapes: bool,
    /// Draw text without anti-aliasing (like `text-rendering: optimizeSpeed`) unless the document says otherwise.
    pub aliased_text: bool,
    /// Scale bitmap images with the nearest neighbour (like `image-rendering: pixelated`) unless the document says otherwise.
    pub pixelated_images: bool,
    /// CSS applied after the styles of the document: recolour icons by class or id, set `fill` of `svg`, define custom properties.
    pub stylesheet: Option<String>,
    /// The value of `currentColor` where the document sets no `color`, as RGB.
    pub current_color: Option<[u8; 3]>,
    /// The picture is composited over this RGBA colour (straight alpha) instead of being transparent.
    pub background: Option<[u8; 4]>,
    /// The size in pixels of a document that has no `width`, `height`, `viewBox` and no content to measure, 100 x 100 when not set.
    pub default_size: Option<(f64, f64)>,
    /// The font family of text that names none, `Times New Roman` when not set.
    pub default_font_family: Option<String>,
}

pub(super) const DEFAULT_LANGUAGE: &str = "en";

pub(super) static DEFAULT_OPTIONS: SvgOptions = SvgOptions {
    languages: Vec::new(),
    aliased_shapes: false,
    aliased_text: false,
    pixelated_images: false,
    stylesheet: None,
    current_color: None,
    background: None,
    default_size: None,
    default_font_family: None,
};

static INTERNED: std::sync::Mutex<Vec<&'static SvgOptions>> = std::sync::Mutex::new(Vec::new());

impl SvgOptions {
    /// A copy that lives for the rest of the process, one per distinct value.
    pub(crate) fn interned(&self) -> &'static Self {
        let mut all = INTERNED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(found) = all.iter().find(|known| ***known == *self) {
            return found;
        }
        let leaked: &'static Self = Box::leak(Box::new(self.clone()));
        all.push(leaked);
        leaked
    }

    pub(super) fn language_matches(&self, wanted: &str) -> bool {
        let matches = |own: &str| wanted == own || wanted.strip_prefix(own).is_some_and(|rest| rest.starts_with('-'));
        if self.languages.is_empty() {
            matches(DEFAULT_LANGUAGE)
        } else {
            self.languages.iter().any(|l| matches(l))
        }
    }
}
