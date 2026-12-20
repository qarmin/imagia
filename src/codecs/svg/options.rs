/// A function that returns the bytes of the file an `image` or `feImage` `href` names, `None` for unknown ones. Asked after `data:` URLs and before the base directory.
#[derive(Clone)]
pub struct SvgResolver(std::sync::Arc<dyn Fn(&str) -> Option<Vec<u8>> + Send + Sync>);

impl SvgResolver {
    pub fn new(resolve: impl Fn(&str) -> Option<Vec<u8>> + Send + Sync + 'static) -> Self {
        Self(std::sync::Arc::new(resolve))
    }

    pub(super) fn resolve(&self, href: &str) -> Option<Vec<u8>> {
        (self.0)(href)
    }
}

impl std::fmt::Debug for SvgResolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SvgResolver")
    }
}

impl PartialEq for SvgResolver {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}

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
    /// Serves the files `image` and `feImage` refer to from memory, an archive or the network the application owns; the directory of [`crate::Decode::svg_base_dir`] is used for what it does not know.
    pub image_resolver: Option<SvgResolver>,
    /// Extension URIs the application handles; a `switch` child (or any element) whose `requiredExtensions` names only these is drawn, none by default.
    pub extensions: Vec<String>,
    /// Forces anti-aliasing of shapes on (`Some(true)`) or off (`Some(false)`) whatever `shape-rendering` says; `None` leaves it to the document and `aliased_shapes`.
    pub force_shape_antialias: Option<bool>,
    /// The same for text and `text-rendering`.
    pub force_text_antialias: Option<bool>,
    /// Forces bitmap images to be scaled with the nearest neighbour (`Some(true)`) or smoothly (`Some(false)`) whatever `image-rendering` says.
    pub force_pixelated_images: Option<bool>,
    /// The moment in seconds at which SMIL animations (`animate`, `set`, `animateTransform`) are evaluated; `None` draws the document as it is written, without animation.
    pub time: Option<f64>,
    /// Most elements of the document (`use` instances count), for untrusted input; can only lower the built-in limit of about a million.
    pub max_elements: Option<usize>,
    /// Deepest nesting of elements (`use` and nested `svg` included); can only lower the built-in limit of 256.
    pub max_depth: Option<usize>,
    /// Most characters of all `text` elements; can only lower the built-in limit of about a million.
    pub max_text_chars: Option<usize>,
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
    image_resolver: None,
    extensions: Vec::new(),
    force_shape_antialias: None,
    force_text_antialias: None,
    force_pixelated_images: None,
    time: None,
    max_elements: None,
    max_depth: None,
    max_text_chars: None,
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
