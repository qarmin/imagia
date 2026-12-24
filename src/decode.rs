use crate::{Error, Format, Image, Limits, Result, codecs, prelude::*};

/// Shrinking applied while decoding: the image becomes `numerator / 8` of its size, `ceil(side * numerator / 8)` per
/// side as libjpeg's scaled decoding. JPEG does it in the DCT domain (only the needed coefficients are transformed, much
/// faster than decoding in full, bit-exact with libjpeg-turbo); other formats decode in full and are averaged down
/// (`Half`, `Quarter`, `Eighth`) or resampled (the other scales).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scale {
    #[default]
    Full,
    SevenEighths,
    ThreeQuarters,
    FiveEighths,
    Half,
    ThreeEighths,
    Quarter,
    Eighth,
}

const FULL_EIGHTHS: u32 = 8;
#[cfg(feature = "svg")]
mod svg_frames;
#[cfg(feature = "svg")]
pub use svg_frames::{MAX_SVG_FRAMES, SvgFrames};

impl Scale {
    /// Every scale, from the largest output to the smallest.
    pub const ALL: [Self; 7] = [
        Self::Full,
        Self::SevenEighths,
        Self::ThreeQuarters,
        Self::FiveEighths,
        Self::Half,
        Self::ThreeEighths,
        Self::Quarter,
    ];

    /// The `M` of the `M/8` this scale keeps (8 for `Full`, 1 for `Eighth`).
    pub const fn numerator(self) -> u32 {
        match self {
            Self::Full => 8,
            Self::SevenEighths => 7,
            Self::ThreeQuarters => 6,
            Self::FiveEighths => 5,
            Self::Half => 4,
            Self::ThreeEighths => 3,
            Self::Quarter => 2,
            Self::Eighth => 1,
        }
    }

    pub fn from_numerator(numerator: u32) -> Option<Self> {
        [Self::Full, Self::Eighth]
            .into_iter()
            .chain(Self::ALL)
            .find(|s| s.numerator() == numerator)
    }

    /// The divisor of the scales that average whole blocks (`Full`, `Half`, `Quarter`, `Eighth`).
    pub const fn integer_factor(self) -> Option<u32> {
        match self {
            Self::Full => Some(1),
            Self::Half => Some(2),
            Self::Quarter => Some(4),
            Self::Eighth => Some(8),
            _ => None,
        }
    }

    /// Output size of a side of `side` pixels.
    pub const fn scaled(self, side: u32) -> u32 {
        (side as u64 * self.numerator() as u64).div_ceil(FULL_EIGHTHS as u64) as u32
    }

    /// `numerator / 8`.
    pub fn ratio(self) -> f32 {
        self.numerator() as f32 / FULL_EIGHTHS as f32
    }

    /// The strongest scale that still leaves an image of at least `target_width` x `target_height`.
    pub fn fitting(width: u32, height: u32, target_width: u32, target_height: u32) -> Self {
        Self::strongest(|s| s.scaled(width) >= target_width && s.scaled(height) >= target_height)
    }

    /// The strongest scale that keeps both sides at least `min_side` (`Full` if none does).
    pub fn largest_keeping(width: u32, height: u32, min_side: u32) -> Self {
        Self::fitting(width, height, min_side, min_side)
    }

    /// The strongest scale of `Half`, `Quarter` and `Eighth` that still leaves `target_width` x `target_height`; the
    /// ones every format can do without resampling.
    pub fn fitting_integer(width: u32, height: u32, target_width: u32, target_height: u32) -> Self {
        [Self::Eighth, Self::Quarter, Self::Half]
            .into_iter()
            .find(|s| s.scaled(width) >= target_width && s.scaled(height) >= target_height)
            .unwrap_or(Self::Full)
    }

    fn strongest(fits: impl Fn(Self) -> bool) -> Self {
        [Self::Eighth]
            .into_iter()
            .chain(Self::ALL.into_iter().rev())
            .find(|&s| fits(s))
            .unwrap_or(Self::Full)
    }

    /// Applies the scale to a decoded full size image.
    pub(crate) fn apply(self, image: &Image) -> Result<Image> {
        match self.integer_factor() {
            Some(factor) => Ok(crate::ops::downscale_box(image, factor)),
            None => crate::ops::downscale_area(image, self.scaled(image.width()), self.scaled(image.height())),
        }
    }
}

pub fn decode(bytes: &[u8]) -> Result<Image> {
    Decode::new(bytes).run()
}

/// Like [`decode`] but keeps floating point samples (`OpenEXR`, Radiance HDR, PFM, TIFF and BC6H floats) unclamped;
/// every other format is converted to 0..1.
pub fn decode_float(bytes: &[u8]) -> Result<crate::FloatImage> {
    Decode::new(bytes).run_float()
}

/// Reads a file of at most `max_bytes` bytes; the size is checked before anything is read and errors name the path.
#[cfg(feature = "std")]
pub fn read_file(path: impl AsRef<std::path::Path>, max_bytes: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let path = path.as_ref();
    let file_error = |e: std::io::Error| Error::File {
        path: path.display().to_string(),
        message: e.to_string(),
        kind: crate::ErrorKind::Io,
    };
    let file = std::fs::File::open(path).map_err(file_error)?;
    let size = file.metadata().map_err(file_error)?.len();
    if size > max_bytes {
        return Err(Error::LimitExceeded {
            what: "file size",
            value: size,
            limit: max_bytes,
        });
    }
    let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
    file.take(max_bytes).read_to_end(&mut bytes).map_err(file_error)?;
    Ok(bytes)
}

/// The format of `bytes`, or when the content does not say (camera RAW files other than DNG have no usable magic
/// bytes) the one the extension of `path` stands for.
#[cfg(feature = "std")]
fn detect_for_path(bytes: &[u8], path: &std::path::Path) -> Option<Format> {
    Format::detect(bytes).or_else(|| Format::from_extension(path.extension()?.to_str()?))
}

/// Decodes a file with the default options; the format comes from the content, camera RAW files also from the
/// extension. Files above `Limits::default().max_bytes` are refused and errors name the path. For options use
/// [`read_file`] and [`Decode`] (with [`Decode::format`]).
#[cfg(feature = "std")]
pub fn decode_file(path: impl AsRef<std::path::Path>) -> Result<Image> {
    let path = path.as_ref();
    let bytes = read_file(path, Limits::default().max_bytes)?;
    let mut decode = Decode::new(&bytes);
    if let Some(format) = detect_for_path(&bytes, path) {
        decode = decode.format(format);
    }
    decode.run().map_err(|e| Error::File {
        path: path.display().to_string(),
        message: e.to_string(),
        kind: e.kind(),
    })
}

pub fn decode_scaled(bytes: &[u8], scale: Scale) -> Result<Image> {
    Decode::new(bytes).scale(scale).run()
}

/// Width, height and channel count from the header, without decoding pixels (where the format allows it).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub bits: u8,
    pub channels: usize,
}

impl Info {
    /// True for gray+alpha and RGBA layouts.
    pub fn has_alpha(&self) -> bool {
        self.channels == GRAY_ALPHA_CHANNELS || self.channels == RGBA_CHANNELS
    }
}

const GRAY_ALPHA_CHANNELS: usize = 2;
const RGBA_CHANNELS: usize = 4;

/// Number of images [`Decode::frames`] returns (animation frames, pages, mip levels); GIF, PNG and WebP are counted from the container without decoding, other formats decode every frame.
pub fn frame_count(bytes: &[u8]) -> Result<usize> {
    if let Some(count) = crate::custom::registered_frame_count(bytes) {
        return count;
    }
    if let Some(count) = Format::detect(bytes).and_then(|f| crate::frame_count::quick_frame_count(f, bytes)) {
        return Ok(count);
    }
    Ok(Decode::new(bytes).frames()?.len())
}

/// What [`decode`] would return (format, size, bits, channels). Most formats are answered from their headers without
/// decoding pixels, so a file cut inside its image data still answers. Decoded are camera raw, ICO and ICNS files, AVIF
/// and HEIF sequences or files that do not state their bit depth, DDS files with BC1 blocks (which decide whether there is
/// alpha) and TIFF layouts whose output only the decode settles (JPEG or `SGILog` compression, CMYK, `CIELab`).
pub fn info(bytes: &[u8]) -> Result<Info> {
    if let Some(info) = crate::custom::registered_info(bytes) {
        return info;
    }
    let format = Format::detect(bytes).ok_or(Error::UnknownFormat)?;
    codecs::info(format, bytes)
}

/// Decoding with options; `decode` and `decode_scaled` cover the common cases.
#[derive(Debug, Clone)]
pub struct Decode<'a> {
    bytes: &'a [u8],
    format: Option<Format>,
    scale: Scale,
    limits: Limits,
    threads: usize,
    partial: bool,
    strict: bool,
    orient: bool,
    srgb: bool,
    intent: crate::RenderingIntent,
    keep_cmyk: bool,
    raw_preview: bool,
    raw_preview_min_long_edge: u32,
    size_hint: Option<(u32, u32)>,
    render_size: Option<(u32, u32)>,
    custom: crate::custom::CustomList,
    #[cfg(feature = "svg")]
    svg_fonts: Option<crate::SvgFonts>,
    #[cfg(feature = "svg")]
    svg_base_dir: Option<std::path::PathBuf>,
    #[cfg(feature = "svg")]
    svg_metrics: codecs::SvgMetrics,
}

impl<'a> Decode<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            bytes,
            format: None,
            scale: Scale::Full,
            limits: Limits::default(),
            threads: 0,
            partial: false,
            strict: false,
            orient: false,
            srgb: false,
            intent: crate::RenderingIntent::default(),
            keep_cmyk: false,
            raw_preview: false,
            raw_preview_min_long_edge: 0,
            size_hint: None,
            render_size: None,
            custom: crate::custom::CustomList::default(),
            #[cfg(feature = "svg")]
            svg_fonts: None,
            #[cfg(feature = "svg")]
            svg_base_dir: None,
            #[cfg(feature = "svg")]
            svg_metrics: codecs::SvgMetrics::default(),
        }
    }

    fn is_strict(&self) -> bool {
        self.strict && !self.partial
    }

    fn options(&self) -> codecs::DecodeOptions {
        codecs::DecodeOptions {
            scale: self.scale,
            limits: self.limits,
            threads: self.threads,
            partial: self.partial,
            strict: self.is_strict(),
            raw_preview: self.raw_preview,
            raw_preview_min_long_edge: self.raw_preview_min_long_edge,
            orient: self.orient,
            to_srgb: self.srgb,
            intent: self.intent,
            size_hint: self.size_hint,
            render_size: self.render_size,
            #[cfg(feature = "svg")]
            svg_fonts: self.svg_fonts.as_ref().map(crate::SvgFonts::interned),
            #[cfg(feature = "svg")]
            svg_base_dir: self.svg_base_dir.as_deref().map(codecs::intern_svg_dir),
            #[cfg(feature = "svg")]
            svg_metrics: self.svg_metrics,
        }
    }

    /// Adds a decoder for this call only; it is asked before the ones of [`crate::register_decoder`] and before the
    /// built-in formats, and applies to every way to decode except [`Decode::run_yuv`] unless [`Decode::format`] is set.
    pub fn decoder(mut self, decoder: alloc::sync::Arc<dyn crate::CustomDecoder>) -> Self {
        self.custom.push(decoder);
        self
    }

    fn custom_context(&self) -> crate::CustomContext {
        crate::CustomContext {
            limits: self.limits,
            threads: self.threads,
            strict: self.is_strict(),
            partial: self.partial,
        }
    }

    fn custom_decode(&self) -> Option<Result<Image>> {
        if self.format.is_some() {
            return None;
        }
        let context = self.custom_context();
        let image = self.custom.decode(self.bytes, &context)?;
        Some(image.and_then(|image| {
            self.limits.check(
                image.width(),
                image.height(),
                image.channels(),
                usize::from(image.bits() > 8) + 1,
            )?;
            if self.scale == Scale::Full {
                Ok(image)
            } else {
                self.scale.apply(&image)
            }
        }))
    }

    fn custom_frames(&self) -> Option<Result<Vec<crate::Frame>>> {
        if self.format.is_some() {
            return None;
        }
        self.custom.frames(self.bytes, &self.custom_context()).or_else(|| {
            let image = self.clone().scale(Scale::Full).custom_decode()?;
            Some(image.map(|image| vec![crate::Frame { image, delay_ms: 0 }]))
        })
    }

    /// Returns four-component JPEGs (CMYK and YCCK, 8 and 12 bit) as [`ColorType::Cmyk`](crate::ColorType::Cmyk) ink amounts instead of converting them to RGB; other images are unaffected. Wins over [`Decode::to_srgb`] for those files; a scale other than `Full` averages the inks afterwards.
    pub fn keep_cmyk(mut self, on: bool) -> Self {
        self.keep_cmyk = on;
        self
    }

    pub(crate) fn input(&self) -> (&'a [u8], Option<Format>) {
        (self.bytes, self.format)
    }

    /// Skips detection; needed for `Format::Raw`.
    pub fn format(mut self, format: Format) -> Self {
        self.format = Some(format);
        self
    }

    pub fn scale(mut self, scale: Scale) -> Self {
        self.scale = scale;
        self
    }

    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Upper bound on the threads one picture may use (TIFF strips and tiles, HEIF grids and colour conversion, JPEG 2000 tiles and code-blocks, JPEG progressive output and restart intervals, PNG sample conversion, EXR blocks, AV1 when 2 or more); 0 picks the number of CPUs, 1 decodes on the calling thread without spawning anything. To decode many files at once use [`crate::Batch`], which splits a thread budget between files and the threads inside each.
    pub fn threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// Returns what could be decoded of a damaged file instead of an error: PNG, TIFF, JPEG, GIF and WebP with truncated or corrupt image data (the missing part comes out as zeros or mid gray) and bad PNG chunk checksums; with the own camera raw decoder, DNG strips and tiles (bad or missing ones stay black), NEF and PEF streams and short uncompressed data; QOI, binary PNM, TGA (the format must be given with [`Decode::format`], a cut file has no detectable header), DDS (top image) and PSD (raw, RLE and ZIP image data) with cut pixel data; HEIF (the coding tree units before the damage of an HEVC slice, grid tiles, overlay layers, raw samples; a lost alpha plane leaves the picture opaque) and AVIF (grid tiles and overlay layers). Other formats still fail.
    pub fn partial(mut self, partial: bool) -> Self {
        self.partial = partial;
        self
    }

    /// With [`Decode::partial`]: width and height of the picture for JPEG files whose frame header (SOF) is destroyed. The sampling is guessed (4:2:0, 4:4:4 or 4:2:2 for three components, whichever decodes without errors), missing tables fall back to the Annex K ones. Other formats ignore it.
    pub fn size_hint(mut self, width: u32, height: u32) -> Self {
        self.size_hint = Some((width, height));
        self
    }

    /// Vector formats (SVG): render into the box `width` x `height`, keeping the aspect ratio, instead of at the intrinsic size (so the result is sharp, not resampled). Overrides [`Decode::scale`]; raster formats ignore it.
    pub fn render_size(mut self, width: u32, height: u32) -> Self {
        self.render_size = Some((width, height));
        self
    }

    /// SVG: the fonts `text` elements are drawn with, instead of the system fonts. Other formats ignore it.
    #[cfg(feature = "svg")]
    pub fn svg_fonts(mut self, fonts: crate::SvgFonts) -> Self {
        self.svg_fonts = Some(fonts);
        self
    }

    /// SVG: the directory that relative file references of `image` and `feImage` elements are read from; without it only `data:` URLs are loaded. References that leave the directory (absolute paths, `..`, symbolic links out of it) and URLs of other schemes are ignored. Other formats ignore it.
    #[cfg(feature = "svg")]
    pub fn svg_base_dir(mut self, dir: impl AsRef<std::path::Path>) -> Self {
        self.svg_base_dir = Some(dir.as_ref().to_path_buf());
        self
    }

    /// SVG: the resolution absolute units (`in`, `cm`, `mm`, `pt`, `pc`) are converted with, 96 by default. Values that are not finite and positive are ignored. Other formats ignore it.
    #[cfg(feature = "svg")]
    pub fn svg_dpi(mut self, dpi: f64) -> Self {
        if dpi.is_finite() && dpi > 0.0 {
            self.svg_metrics.dpi = dpi;
        }
        self
    }

    /// SVG: parses the document once into an [`crate::SvgTree`] that is drawn many times, at any size and with a transform. Uses the fonts, base directory, dpi, font size and limits of this call.
    #[cfg(feature = "svg")]
    pub fn svg_tree(&self) -> Result<crate::SvgTree> {
        crate::SvgTree::parse(self.bytes, &self.options())
    }

    /// SVG: settings that are not part of the document (languages, aliasing, a style sheet, `currentColor`, background, default size and font family), see [`crate::SvgOptions`]. Other formats ignore it.
    #[cfg(feature = "svg")]
    pub fn svg_options(mut self, options: &crate::SvgOptions) -> Self {
        self.svg_metrics.options = options.interned();
        self
    }

    /// SVG: evaluates SMIL animations (`animate`, `set`, `animateTransform`, `animateMotion`) and CSS `@keyframes` animations at this moment in seconds; without it the document is drawn as written, with its animations ignored. Non-finite values are ignored. Other formats ignore it.
    #[cfg(feature = "svg")]
    pub fn svg_time(mut self, seconds: f64) -> Self {
        if seconds.is_finite() {
            self.svg_metrics.time = Some(seconds);
        }
        self
    }

    /// SVG: the font size in pixels of the root element and of `em`/`ex` without a `font-size`, 12 by default. Values that are not finite and positive are ignored. Other formats ignore it.
    #[cfg(feature = "svg")]
    pub fn svg_font_size(mut self, size: f64) -> Self {
        if size.is_finite() && size > 0.0 {
            self.svg_metrics.font_size = size;
        }
        self
    }

    /// Every anomaly the strict checks find, not just the first: all bad CRCs, a missing IEND and trailing data for PNG (with chunk offsets); the first one only for the other formats (see [`Decode::strict`]). Empty for a file that passes them. Does not decode.
    pub fn anomalies(&self) -> Result<Vec<Error>> {
        let format = match self.format {
            Some(format) => format,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        Ok(codecs::strict::anomalies(format, self.bytes))
    }

    /// A cheap damage check for file finders: [`Decode::strict`] semantics, but the picture is thrown away and a JPEG is decoded at 1/8 size (every entropy-coded block is still read, the inverse DCT and the full-size buffer are not). `Ok` means the file decodes without any anomaly; the error says what is wrong ([`Error::kind`]). [`Decode::scale`] and [`Decode::partial`] are overridden.
    pub fn check(mut self) -> Result<()> {
        let format = match self.format {
            Some(format) => format,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        self.strict = true;
        self.partial = false;
        if format == Format::Jpeg {
            self.scale = Scale::Eighth;
        }
        self.format = Some(format);
        self.run().map(drop)
    }

    /// For tools that look for damaged files: also fails on what the decoders tolerate by default. PNG: a bad CRC in any chunk, missing IEND, data after IEND. JPEG: a missing EOI, a cut segment, bytes after EOI other than zero padding, a restart marker out of order or count, a Huffman-coded scan that runs out of data before its last block (also when an EOI closes it). GIF: a missing trailer, a cut block, data after the trailer. WebP: a RIFF size that differs from the file size. BMP: a file size field (when set) that differs from the file size. DPX: a file size field beyond the end of the file. HDR: data after the last scanline. EXR: a chunk outside the file, also of the parts that are not decoded, or data after the last one. JPEG XL: a frame outside the file, also after the first picture of an animation, or data after the last one. HEIC: a picture that does not match the hash (MD5, CRC or checksum) in its stream, when there is one. ICNS: a length field or chunk that disagrees with the file size. ICO/CUR: an image outside the file. TIFF: an IFD chain that loops or leaves the file, an entry value outside the file. HEIF, AVIF, JPEG XL and JPEG 2000: a box that is cut or leaves the file; HEIF and AVIF: an item outside the file, item ids that do not match, a decoded size other than the declared one; JPEG 2000 and HTJ2K, bare or in a JP2 file: a tile or tile-part that is missing or cut, a missing end of the codestream or data after it, an image header that differs from it. QOI: a missing end marker. PNM, DDS, PSD and TGA: pixel data of another length than the header asks for. Other formats are as strict as the default decode. Not combined with [`Decode::partial`], which wins when both are set.
    pub fn strict(mut self, strict: bool) -> Self {
        self.strict = strict;
        self
    }

    /// Applies the EXIF orientation of JPEG, PNG, WebP, TIFF and camera RAW files, so the pixels come out upright. HEIF, AVIF and
    /// JPEG XL decoders always apply the orientation of the file; other formats have none. For the orientation of an
    /// image that is already decoded see [`Image::apply_orientation`] and [`crate::Metadata::orientation`].
    pub fn orient(mut self, orient: bool) -> Self {
        self.orient = orient;
        self
    }

    /// Camera RAW only: returns the JPEG preview embedded in the file (full size when the camera stored one, else the
    /// preview or thumbnail) instead of demosaicing the sensor data, which is several times faster. Files without any
    /// embedded picture are developed as usual.
    pub fn raw_preview(mut self, raw_preview: bool) -> Self {
        self.raw_preview = raw_preview;
        self
    }

    /// With [`Decode::raw_preview`]: uses the embedded picture only when its longer side has at least `pixels`,
    /// otherwise the sensor data is developed (an embedded thumbnail is too small for a large output).
    pub fn raw_preview_min_long_edge(mut self, pixels: u32) -> Self {
        self.raw_preview_min_long_edge = pixels;
        self
    }

    /// Converts the pixels to sRGB with the ICC profile embedded in the file ([`crate::to_srgb`]; CMYK JPEG, TIFF and PSD files through
    /// [`crate::cmyk_to_srgb`], also with [`Decode::scale`]); files without a profile, with a profile this crate
    /// cannot read or whose pixels are not described by it come out unchanged.
    #[allow(clippy::wrong_self_convention)]
    pub fn to_srgb(mut self, srgb: bool) -> Self {
        self.srgb = srgb;
        self
    }

    /// With [`Decode::to_srgb`]: the rendering intent of the lookup tables of the embedded profile ([`crate::to_srgb_with`]); perceptual by default.
    pub fn rendering_intent(mut self, intent: crate::RenderingIntent) -> Self {
        self.intent = intent;
        self
    }

    /// All frames of an animated GIF, APNG, WebP, AVIF, HEIF or JPEG XL composed onto the canvas (RGBA, `Scale` is ignored); the pages of TIFF; every mip level, array layer, cube face and depth slice of a DDS texture (level by level, largest first); other formats
    /// give their image as the only frame. The total size is bound by `Limits::max_bytes`. [`Decode::orient`] and [`Decode::to_srgb`] apply to every frame, for TIFF with the tags of each page.
    pub fn frames(self) -> Result<Vec<crate::Frame>> {
        if let Some(frames) = self.custom_frames() {
            return frames;
        }
        let format = self.frames_format()?;
        if !crate::animation::holds_frames(format) {
            return self.only_frame();
        }
        crate::animation::decode_frames(format, self.bytes, &self.options())
    }

    /// The format of a file whose frames are asked for, after its strict checks.
    fn frames_format(&self) -> Result<Format> {
        let format = self.detected()?;
        if self.is_strict() {
            codecs::strict::check(format, self.bytes)?;
        }
        Ok(format)
    }

    fn only_frame(self) -> Result<Vec<crate::Frame>> {
        let image = self.scale(Scale::Full).run()?;
        Ok(vec![crate::Frame { image, delay_ms: 0 }])
    }

    /// Like [`Decode::frames`] as an iterator; JPEG XL, GIF, APNG and WebP animations are rendered frame by frame, AVIF and HEIF sequences one frame ahead on a helper thread (all of them up front on WebAssembly, which has no threads), other formats
    /// decode everything up front.
    pub fn frame_iter(self) -> Result<crate::FrameIter> {
        if let Some(frames) = self.custom_frames() {
            return Ok(crate::FrameIter::decoded(frames?));
        }
        let format = self.frames_format()?;
        if !crate::animation::holds_frames(format) {
            return Ok(crate::FrameIter::decoded(self.only_frame()?));
        }
        crate::animation::frame_iter(format, self.bytes, &self.options())
    }

    /// The picture as `f32` samples: those of the file for float formats (not clamped, unlike [`Decode::run`]), the integer samples divided by their maximum for the others. Always at full size. [`Decode::to_srgb`] is ignored for formats that can hold float samples (`OpenEXR`, HDR, PNM, TIFF, DDS, PSD, JPEG XL).
    pub fn run_float(self) -> Result<crate::FloatImage> {
        if self.format.is_none()
            && let Some(result) = self.custom.decode_float(self.bytes, &self.custom_context())
        {
            return result;
        }
        let format = match self.format {
            Some(f) => f,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        if !codecs::holds_float(format) {
            return self
                .scale(Scale::Full)
                .run()
                .map(|image| crate::FloatImage::from_image(&image));
        }
        let options = codecs::DecodeOptions {
            scale: Scale::Full,
            ..self.options()
        };
        let image = codecs::decode_float(format, self.bytes, &options)?;
        Ok(match self.orientation(format) {
            Some(orientation) => image.apply_orientation(orientation),
            None => image,
        })
    }

    /// The image together with the EXIF, ICC and XMP bytes of the file (empty for formats that carry none).
    pub fn run_with_metadata(self) -> Result<(Image, crate::Metadata)> {
        let metadata = crate::metadata(self.bytes).unwrap_or_default();
        Ok((self.run()?, metadata))
    }

    /// [`Decode::run`] into a buffer the caller keeps between pictures: `buffer` is cleared and receives the
    /// interleaved samples (8-bit as they are, 9 to 16-bit as little-endian `u16`), the returned [`Info`] describes
    /// them. Baseline and progressive JPEG without [`Decode::orient`], [`Decode::to_srgb`] and [`Decode::partial`] are
    /// decoded straight into its allocation; other formats are decoded as usual and copied in. On an error `buffer`
    /// may be left empty. Unlike `run`, a file whose format is not detected fails even with `partial` (no search for
    /// a later image signature).
    pub fn run_into(self, buffer: &mut Vec<u8>) -> Result<Info> {
        let (format, image) = match self.run_or_write(false, buffer)? {
            Written::Direct(info) => return Ok(info),
            Written::Image(format, image) => (format, image),
        };
        buffer.clear();
        match image.pixels() {
            crate::Pixels::U8(samples) => buffer.extend_from_slice(samples),
            crate::Pixels::U16(samples) => buffer.extend(samples.iter().flat_map(|s| s.to_le_bytes())),
        }
        Ok(Info {
            format,
            width: image.width(),
            height: image.height(),
            bits: image.bits(),
            channels: image.channels(),
        })
    }

    /// Any image as opaque or translucent RGBA with 8 bits per sample (gray replicated, alpha added or kept, deeper and
    /// shallower samples scaled) into a buffer the caller keeps between pictures, the layout of GUI textures:
    /// `buffer` is resized to `width * height * 4` and its allocation reused, the returned [`Info`] has 4 channels and
    /// 8 bits. Baseline and progressive JPEG are decoded straight into it under the conditions of [`Decode::run_into`];
    /// other formats are decoded as usual and converted in one pass. On an error `buffer` may be left empty.
    pub fn run_rgba_into(self, buffer: &mut Vec<u8>) -> Result<Info> {
        let (format, image) = match self.run_or_write(true, buffer)? {
            Written::Direct(info) => return Ok(info),
            Written::Image(format, image) => (format, image),
        };
        buffer.clear();
        buffer.resize(image.pixel_count() * 4, 0);
        image.write_rgba8(buffer)?;
        Ok(Info {
            format,
            width: image.width(),
            height: image.height(),
            bits: 8,
            channels: 4,
        })
    }

    /// The picture decoded into `buffer` where a decoder can do that, else as an image to copy from.
    fn run_or_write(self, rgba: bool, buffer: &mut Vec<u8>) -> Result<Written> {
        if let Some(image) = self.custom_decode() {
            return Ok(Written::Image(Format::Custom, image?));
        }
        let format = self.detected()?;
        if let Some(info) = self.direct_into(format, rgba, buffer)? {
            return Ok(Written::Direct(info));
        }
        Ok(Written::Image(format, self.run()?))
    }

    fn detected(&self) -> Result<Format> {
        match self.format {
            Some(f) => Ok(f),
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat),
        }
    }

    /// The own JPEG decoder writing into `buffer` when nothing asks for a step it cannot do on the way.
    fn direct_into(&self, format: Format, rgba: bool, buffer: &mut Vec<u8>) -> Result<Option<Info>> {
        if self.orient || self.srgb || self.partial {
            return Ok(None);
        }
        codecs::decode_into(format, self.bytes, &self.options(), rgba, buffer)
    }

    /// The YCbCr planes of a JPEG in the chroma sampling of the file (4:4:4, 4:2:2 or 4:2:0, Y alone for
    /// grayscale), without upsampling and conversion to RGB, for viewers that convert on the GPU. The samples use the
    /// full range BT.601 matrix of JFIF. [`Decode::scale`] (at 1/2 and below the chroma planes can come out larger
    /// than the file's sampling, as in libjpeg-turbo), [`Decode::limits`], [`Decode::threads`],
    /// [`Decode::partial`] and [`Decode::strict`] apply. Fails with [`Error::Unsupported`] for other formats and for
    /// RGB, CMYK, 12-bit, lossless and hierarchical JPEG or other sampling factors, and with
    /// [`Error::InvalidArgument`] when [`Decode::orient`] or [`Decode::to_srgb`] is set.
    pub fn run_yuv(self) -> Result<crate::YuvImage> {
        let mut data = Vec::new();
        let layout = self.run_yuv_into(&mut data)?;
        Ok(crate::YuvImage { layout, data })
    }

    /// [`Decode::run_yuv`] into a buffer the caller keeps between pictures: `buffer` is resized to
    /// [`crate::YuvLayout::data_len`] and its allocation reused. On an error `buffer` may be left empty.
    pub fn run_yuv_into(self, buffer: &mut Vec<u8>) -> Result<crate::YuvLayout> {
        if self.orient || self.srgb {
            return Err(Error::InvalidArgument(
                "YCbCr planes are decoded without orientation and colour management".into(),
            ));
        }
        let format = match self.format {
            Some(f) => f,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        codecs::decode_yuv(format, self.bytes, &self.options(), buffer)
    }

    pub fn run(self) -> Result<Image> {
        if !self.partial || self.format.is_some() {
            return self.run_at_start();
        }
        let carve = self.clone();
        match self.run_at_start() {
            Ok(image) => Ok(image),
            Err(error) => carve.carve(error),
        }
    }

    /// Partial mode with an unknown or failing start: the largest picture decoded from a later image signature.
    fn carve(self, error: Error) -> Result<Image> {
        let mut best: Option<Image> = None;
        crate::report::keep_extent(None);
        for at in carve_offsets(self.bytes) {
            let mut attempt = self.clone();
            attempt.bytes = &self.bytes[at..];
            let (result, extent) = crate::report::separately(|| attempt.run_at_start());
            if let Ok(image) = result {
                let area = |i: &Image| u64::from(i.width()) * u64::from(i.height());
                if best.as_ref().is_none_or(|b| area(&image) > area(b)) {
                    best = Some(image);
                    crate::report::keep_extent(extent);
                }
            }
        }
        best.ok_or(error)
    }

    /// The orientation still to be applied to decoded pixels.
    fn orientation(&self, format: Format) -> Option<crate::ops::Orientation> {
        (self.orient && matches!(format, Format::Jpeg | Format::Png | Format::Webp | Format::Tiff))
            .then(|| crate::metadata(self.bytes).ok().and_then(|m| m.orientation))
            .flatten()
    }

    fn run_at_start(self) -> Result<Image> {
        if let Some(result) = self.custom_decode() {
            return result;
        }
        let format = match self.format {
            Some(f) => f,
            None => Format::detect(self.bytes).ok_or(Error::UnknownFormat)?,
        };
        let options = self.options();
        let inks = self.cmyk_inks(format);
        let cmyk = if inks.is_some() { None } else { self.cmyk_srgb(format) };
        let converted = cmyk.is_some() || inks.is_some();
        if converted && self.is_strict() {
            // the ink decoders tolerate damage
            codecs::decode(format, self.bytes, &options)?;
        }
        let (image, scaled) = match (inks, cmyk) {
            (Some(image), _) => (image, false),
            (None, Some(image)) => (image, true),
            (None, None) => codecs::decode(format, self.bytes, &options)?,
        };
        let image = if scaled || self.scale == Scale::Full {
            image
        } else {
            self.scale.apply(&image)?
        };
        let orientation = self.orientation(format);
        #[cfg(any(feature = "jpeg", feature = "png", feature = "webp", feature = "tiff"))]
        if let Some(orientation) = orientation {
            crate::report::change_extent(|extent| orientation.turn_extent(extent));
        }
        let icc = (self.srgb && !converted)
            .then(|| crate::metadata(self.bytes).ok().and_then(|m| m.icc))
            .flatten();
        Ok(finish(image, orientation, icc.as_deref(), self.intent))
    }
}

/// The picture turned upright and converted to sRGB, each when the file says how.
pub(crate) fn finish(
    image: Image,
    orientation: Option<crate::ops::Orientation>,
    icc: Option<&[u8]>,
    intent: crate::RenderingIntent,
) -> Image {
    let image = match orientation {
        Some(o) => image.apply_orientation(o),
        None => image,
    };
    match icc.map(|icc| crate::to_srgb_with(&image, icc, intent)) {
        Some(Ok(converted)) => converted,
        _ => image,
    }
}

impl Decode<'_> {
    /// A CMYK or YCCK JPEG as [`ColorType::Cmyk`] ink amounts, when [`Decode::keep_cmyk`] asks for it.
    #[cfg(feature = "jpeg")]
    fn cmyk_inks(&self, format: Format) -> Option<Image> {
        if !self.keep_cmyk || format != Format::Jpeg {
            return None;
        }
        let (width, height, bits, inks) = self.full_size_inks()?;
        Image::from_samples(width, height, bits, crate::ColorType::Cmyk, inks).ok()
    }

    #[cfg(feature = "jpeg")]
    fn full_size_inks(&self) -> Option<(u32, u32, u8, Vec<u16>)> {
        let (width, height, bits, inks) = codecs::jpeg::decode_cmyk16(self.bytes, &self.limits, self.partial).ok()?;
        Some((width as u32, height as u32, bits as u8, inks))
    }

    #[cfg(not(feature = "jpeg"))]
    #[allow(clippy::unused_self)]
    fn cmyk_inks(&self, _format: Format) -> Option<Image> {
        None
    }

    /// A CMYK or YCCK JPEG converted through its embedded CMYK ICC profile, when [`Decode::to_srgb`] asks for it and
    /// the file has a usable profile.
    #[cfg(feature = "jpeg")]
    fn cmyk_srgb(&self, format: Format) -> Option<Image> {
        if !self.srgb || format != Format::Jpeg {
            return None;
        }
        const CMYK_CHANNELS: usize = 4;
        const EIGHT_BITS: u8 = 8;
        let info = codecs::jpeg_family_info(format, self.bytes).ok()?;
        if info.channels != CMYK_CHANNELS {
            return None;
        }
        let icc = crate::metadata(self.bytes).ok()?.icc?;
        let (width, height, bits, inks) = if self.scale == Scale::Full {
            self.full_size_inks()?
        } else {
            let (width, height, inks) =
                codecs::jpeg::decode_cmyk_scaled(self.bytes, self.scale, &self.limits, self.partial).ok()?;
            (
                width as u32,
                height as u32,
                EIGHT_BITS,
                inks.into_iter().map(u16::from).collect(),
            )
        };
        crate::cmyk_to_srgb_with(width, height, bits, &inks, &icc, self.intent).ok()
    }

    #[cfg(not(feature = "jpeg"))]
    #[allow(clippy::unused_self)]
    fn cmyk_srgb(&self, _format: Format) -> Option<Image> {
        None
    }
}

enum Written {
    Direct(Info),
    Image(Format, Image),
}

const CARVE_SIGNATURES: [&[u8]; 7] = [
    b"\x89PNG\r\n\x1a\n",
    b"GIF87a",
    b"GIF89a",
    b"\xFF\xD8\xFF",
    b"qoif",
    b"8BPS",
    b"DDS ",
];

/// Offsets after the start where a strong image signature begins (at most 8, in file order).
fn carve_offsets(bytes: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    for at in 1..bytes.len() {
        let rest = &bytes[at..];
        let riff = rest.len() >= 12 && &rest[..4] == b"RIFF" && &rest[8..12] == b"WEBP";
        if riff || CARVE_SIGNATURES.iter().any(|s| rest.starts_with(s)) {
            found.push(at);
            if found.len() == 8 {
                break;
            }
        }
    }
    found
}
