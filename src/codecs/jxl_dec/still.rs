//! Still images: the frames of a codestream are rendered, composed on the canvas and the first visible one is converted to an `Image`. The colour encoding of XYB frames is applied by `colour.rs`.

use super::{
    Preamble,
    bitreader::BitReader,
    blend::ReferenceStore,
    colour::OutputColour,
    compose::{Compositor, RenderedFrame},
    container,
    frame::{Encoding, FrameHeader, FrameType, Toc},
    frame_decode::{ModularFrame, decode_modular_frame},
    headers::{BitDepth, CustomTransformData, ImageHeader, ImageMetadata, ec_type},
    modular::transform::{Channel, ChannelInfo},
    noise::{NoiseParams, add_noise, synthesize},
    patches::{Patches, apply_patch_ref},
    read_preamble,
    splines::Splines,
    upsample::upsample,
    vardct::{
        frame::decode_vardct_frame,
        hf_dequant::SamplePlane,
        lf_image::channel_shifts,
        restoration::{epf, gaborish, xyb_to_linear_rgb},
    },
};
use crate::{
    ColorType, Error, FloatImage, Image, Result, codecs::DecodeOptions, image::Pixels, threading::for_each_chunk_mut,
};

const CODEC: &str = "jxl";
/// EXIF orientations from this one on swap width and height.
const FIRST_TRANSPOSED_ORIENTATION: u32 = 5;

/// The visible frames of a codestream one at a time: each is rendered, composed on the canvas and converted when asked for.
pub(crate) struct FrameStream {
    body: Vec<u8>,
    at: usize,
    header: ImageHeader,
    icc: Option<Vec<u8>>,
    options: DecodeOptions,
    compositor: Compositor,
    lf_frames: LfFrames,
    counts: FrameCounts,
    finished: bool,
}

type LfFrames = [Option<[SamplePlane; 3]>; 4];

/// The position of a frame in the stream, the seed of its noise: the visible frames up to and including it, and the invisible ones since the last visible one.
#[derive(Clone, Copy, Default)]
struct FrameCounts {
    visible: usize,
    invisible: usize,
}

impl FrameCounts {
    fn including(self, header: &FrameHeader) -> Self {
        if header.is_visible() {
            Self {
                visible: self.visible + 1,
                invisible: 0,
            }
        } else {
            Self {
                invisible: self.invisible + 1,
                ..self
            }
        }
    }
}

/// What earlier frames leave for the next one.
struct Earlier<'a> {
    store: &'a ReferenceStore,
    lf_frames: &'a LfFrames,
    counts: FrameCounts,
}

impl FrameStream {
    pub(crate) fn open(bytes: &[u8], options: &DecodeOptions) -> Result<Self> {
        let stream = container::codestream(bytes)?;
        let body = stream
            .strip_prefix(&[0xFF, 0x0A])
            .ok_or_else(|| {
                Error::corrupt(CODEC, "missing codestream signature").with_kind(crate::ErrorKind::BadHeader)
            })?
            .to_vec();
        let mut reader = BitReader::new(&body);
        let Preamble { header, icc } = read_preamble(&mut reader)?;
        options.limits.check(header.size.width, header.size.height, 4, 2)?;
        let compositor = Compositor::new(&header);
        Ok(Self {
            at: reader.bit_position() / 8,
            body,
            header,
            icc,
            options: *options,
            compositor,
            lf_frames: Default::default(),
            counts: FrameCounts::default(),
            finished: false,
        })
    }

    pub(crate) fn header(&self) -> &ImageHeader {
        &self.header
    }

    pub(crate) fn icc(&self) -> Option<&[u8]> {
        self.icc.as_deref()
    }

    /// The number of visible frames, from the frame headers alone.
    pub(crate) fn visible_frames(&self) -> usize {
        let mut at = self.at;
        let mut count = 0;
        while let Some(rest) = self.body.get(at..) {
            let mut reader = BitReader::new(rest);
            let Ok(header) = FrameHeader::parse(&mut reader, &self.header) else {
                break;
            };
            let Ok(toc) = Toc::parse(&mut reader, &header) else {
                break;
            };
            if header.is_visible() {
                count += 1;
            }
            at += reader.bit_position() / 8 + toc.total_size;
            if header.is_last {
                break;
            }
        }
        count
    }

    /// The next visible canvas (colour planes, then extra channels) and its duration in ticks; `None` after the last frame.
    fn next_canvas(&mut self) -> Result<Option<(Vec<SamplePlane>, u32)>> {
        while !self.finished {
            let rendered = render_frame(
                &self.body,
                self.at,
                &self.header,
                &self.options,
                &Earlier {
                    store: self.compositor.store(),
                    lf_frames: &self.lf_frames,
                    counts: self.counts,
                },
            )
            .inspect_err(|_| self.finished = true)?;
            self.counts = self.counts.including(&rendered.header);
            self.at += rendered.size;
            let (last, duration) = (rendered.header.is_last, rendered.header.duration);
            self.finished = last || self.at >= self.body.len();
            if rendered.header.frame_type == FrameType::LfFrame {
                let slot = self
                    .lf_frames
                    .get_mut(rendered.header.lf_level as usize - 1)
                    .ok_or_else(|| Error::corrupt(CODEC, "LF frame level"))?;
                *slot = rendered
                    .frame
                    .before_ct
                    .as_ref()
                    .and_then(|p| p.iter().take(3).cloned().collect::<Vec<_>>().try_into().ok());
            }
            let canvas = self
                .compositor
                .push(&rendered.header, rendered.frame)
                .inspect_err(|_| self.finished = true)?;
            if let Some(canvas) = canvas.filter(|_| last || duration > 0) {
                return Ok(Some((canvas, duration)));
            }
        }
        Ok(None)
    }

    pub(crate) fn next_image(&mut self) -> Result<Option<(Image, u32)>> {
        let Some((canvas, duration)) = self.next_canvas()? else {
            return Ok(None);
        };
        let image = canvas_to_image(&canvas, &self.header, self.options.threads)?;
        let image = match self.orientation() {
            Some(orientation) => image.apply_orientation(orientation),
            None => image,
        };
        Ok(Some((image, duration)))
    }

    /// Like `next_image`, but with the samples as floats in the output colour encoding, neither clamped nor rounded.
    pub(crate) fn next_float(&mut self) -> Result<Option<FloatImage>> {
        let Some((canvas, _)) = self.next_canvas()? else {
            return Ok(None);
        };
        let float = canvas_to_float(&canvas, &self.header)?;
        Ok(Some(match self.orientation() {
            Some(orientation) => orient_float(&float, orientation)?,
            None => float,
        }))
    }

    fn orientation(&self) -> Option<crate::ops::Orientation> {
        crate::ops::Orientation::from_exif(self.header.metadata.orientation as u16)
            .filter(|o| *o != crate::ops::Orientation::Normal)
    }
}

pub(crate) fn decode_still(bytes: &[u8], options: &DecodeOptions) -> Result<Image> {
    let (image, _) = FrameStream::open(bytes, options)?
        .next_image()?
        .ok_or_else(|| Error::corrupt(CODEC, "no visible frame"))?;
    Ok(image)
}

/// Size and layout from the image header, the same as [`decode_still`] gives.
pub(crate) fn info(bytes: &[u8]) -> Option<crate::Info> {
    let stream = container::codestream(bytes).ok()?;
    let header = ImageHeader::parse(&mut BitReader::new(stream.strip_prefix(&[0xFF, 0x0A])?)).ok()?;
    let (mut width, mut height) = (header.size.width, header.size.height);
    if header.metadata.orientation >= FIRST_TRANSPOSED_ORIENTATION {
        core::mem::swap(&mut width, &mut height);
    }
    Some(crate::Info {
        format: crate::Format::Jxl,
        width,
        height,
        bits: output_bits(&header),
        channels: canvas_layout(&header).0.channels(),
    })
}

struct Rendered {
    header: FrameHeader,
    size: usize,
    frame: RenderedFrame,
}

fn render_frame(
    body: &[u8],
    at: usize,
    image: &ImageHeader,
    options: &DecodeOptions,
    earlier: &Earlier,
) -> Result<Rendered> {
    let probe = FrameHeader::parse(
        &mut BitReader::new(
            body.get(at..)
                .ok_or_else(|| Error::corrupt(CODEC, "truncated frame").with_kind(crate::ErrorKind::Truncated))?,
        ),
        image,
    )?;
    if image.metadata.xyb_encoded || probe.encoding == Encoding::VarDct || needs_filters(&probe) {
        render_filtered_frame(body, at, image, options, earlier, &probe)
    } else {
        render_plain_frame(body, at, image, options, earlier.store)
    }
}

/// Whether a modular frame needs its colour channels as three planes: for the filters and features drawn on them, for the YCbCr conversion or as an LF image.
fn needs_filters(header: &FrameHeader) -> bool {
    header.frame_type == FrameType::LfFrame
        || header.do_ycbcr
        || header.flags.noise()
        || header.flags.splines()
        || header.restoration.gaborish.is_some()
        || header.restoration.epf.as_ref().is_some_and(|p| p.iterations > 0)
}

/// Crops `plane` to its top-left `width` x `height` samples.
fn tighten(plane: &mut SamplePlane, width: usize, height: usize) {
    if plane.width == width && plane.data.len() == width * height {
        return;
    }
    let mut data = Vec::with_capacity(width * height);
    for row in plane.data.chunks_exact(plane.width).take(height) {
        data.extend_from_slice(&row[..width]);
    }
    *plane = SamplePlane { width, height, data };
}

/// How the integers of a modular channel map to 0..1: scaled by the maximum, or the bit pattern of a float with `exponent_bits`.
#[derive(Clone, Copy)]
enum SampleFormat {
    Integer { max: i64 },
    Float { bits: u32, exponent_bits: u32 },
}

impl SampleFormat {
    fn of(depth: &BitDepth) -> Self {
        if depth.float_sample {
            Self::Float {
                bits: depth.bits_per_sample,
                exponent_bits: depth.exponent_bits,
            }
        } else {
            Self::Integer {
                max: (1i64 << depth.bits_per_sample.clamp(1, 31)) - 1,
            }
        }
    }

    fn to_unit(self, value: i32) -> f32 {
        match self {
            Self::Integer { max } => value as f32 / max as f32,
            Self::Float { bits, exponent_bits } => float_from_bits(value as u32, bits, exponent_bits),
        }
    }
}

/// The float whose IEEE-like encoding with `bits` in total and `exponent_bits` of exponent is `value`.
fn float_from_bits(value: u32, bits: u32, exponent_bits: u32) -> f32 {
    if bits == 32 && exponent_bits == 8 {
        return f32::from_bits(value);
    }
    let mantissa_bits = bits - exponent_bits - 1;
    let sign = if value >> (bits - 1) & 1 == 1 { -1.0 } else { 1.0 };
    let exponent = (value >> mantissa_bits) & ((1 << exponent_bits) - 1);
    let mantissa = (value & ((1 << mantissa_bits) - 1)) as f32 / (1u64 << mantissa_bits) as f32;
    let bias = (1i32 << (exponent_bits - 1)) - 1;
    if exponent == 0 {
        sign * mantissa * 2f32.powi(1 - bias)
    } else {
        sign * (1.0 + mantissa) * 2f32.powi(exponent as i32 - bias)
    }
}

/// Channel as 0..1 floats; channels of another size (subsampled extra channels) become zeros.
fn channel_plane(channel: &Channel, format: SampleFormat, size: (usize, usize)) -> SamplePlane {
    if (channel.info.width, channel.info.height) != size {
        return SamplePlane {
            width: size.0,
            height: size.1,
            data: vec![0.0; size.0 * size.1],
        };
    }
    SamplePlane {
        width: size.0,
        height: size.1,
        data: channel.data.iter().map(|&v| format.to_unit(v)).collect(),
    }
}

fn extra_format(meta: &ImageMetadata, index: usize) -> SampleFormat {
    SampleFormat::of(&meta.extra_channels[index].bit_depth)
}

fn apply_patches(
    planes: &mut [SamplePlane],
    patches: &Patches,
    store: &ReferenceStore,
    image: &ImageHeader,
) -> Result<()> {
    let premultiplied: Vec<bool> = image
        .metadata
        .extra_channels
        .iter()
        .map(|e| e.alpha_associated)
        .collect();
    for patch_ref in &patches.refs {
        let reference = store
            .get(patch_ref.ref_idx)
            .ok_or_else(|| Error::corrupt(CODEC, "patch from an empty reference slot"))?;
        apply_patch_ref(
            planes,
            reference,
            patch_ref,
            planes.len() - premultiplied.len(),
            &premultiplied,
        )?;
    }
    Ok(())
}

/// Plane of extra channel `index`. One coded smaller than the colour channels is upsampled to the frame size in one step, or, when `patched`, only to the coded colour size the patches are drawn at; subsampled ones become zeros.
fn extra_plane(
    channel: &Channel,
    index: usize,
    header: &FrameHeader,
    image: &ImageHeader,
    patched: bool,
    threads: usize,
) -> SamplePlane {
    let info = channel.info;
    let format = extra_format(&image.metadata, index);
    let coded = (header.coded_width() as usize, header.coded_height() as usize);
    let dim_shift = image.metadata.extra_channels[index].dim_shift;
    if (info.width, info.height) == coded || dim_shift != 0 || info.hshift <= 0 || info.hshift != info.vshift {
        return channel_plane(channel, format, coded);
    }
    let (factor, (width, height)) = if patched {
        (1 << info.hshift, coded)
    } else {
        (header.ec_upsampling[index], header.rendered_size())
    };
    let src: Vec<f32> = channel.data.iter().map(|&v| format.to_unit(v)).collect();
    SamplePlane {
        width,
        height,
        data: upsample_cropped(
            &src,
            info.width,
            info.height,
            factor,
            width,
            height,
            &image.transform,
            threads,
        ),
    }
}

/// Upsamples planes of the coded size to the frame size; extra channels may have that size already.
fn upsample_planes(
    planes: &mut [SamplePlane],
    factor: u32,
    size: (usize, usize),
    transform: &CustomTransformData,
    threads: usize,
) {
    if factor <= 1 {
        return;
    }
    for plane in planes.iter_mut().filter(|p| (p.width, p.height) != size) {
        let data = upsample_cropped(
            &plane.data,
            plane.width,
            plane.height,
            factor,
            size.0,
            size.1,
            transform,
            threads,
        );
        *plane = SamplePlane {
            width: size.0,
            height: size.1,
            data,
        };
    }
}

fn render_plain_frame(
    body: &[u8],
    at: usize,
    image: &ImageHeader,
    options: &DecodeOptions,
    store: &ReferenceStore,
) -> Result<Rendered> {
    let meta = &image.metadata;
    let ModularFrame {
        header: fh,
        patches,
        channels,
        size: frame_bytes,
        ..
    } = decode_modular_frame(body, at, image, &options.limits, options.threads, options.partial)?;
    let size = fh.rendered_size();
    let coded = (fh.coded_width() as usize, fh.coded_height() as usize);
    let colour_format = SampleFormat::of(&meta.bit_depth);
    let inner = (crate::threading::resolve(options.threads) / channels.len().max(1)).max(1);
    let mut planes: Vec<SamplePlane> = crate::threading::map_parallel(
        &channels.iter().enumerate().collect::<Vec<_>>(),
        options.threads,
        |&(i, channel)| match i.checked_sub(fh.encoded_color_channels) {
            None => channel_plane(channel, colour_format, coded),
            Some(e) => extra_plane(channel, e, &fh, image, patches.is_some(), inner),
        },
    );
    if let Some(patches) = &patches {
        apply_patches(&mut planes, patches, store, image)?;
    }
    upsample_planes(&mut planes, fh.upsampling, size, &image.transform, options.threads);
    Ok(Rendered {
        header: fh,
        size: frame_bytes,
        frame: RenderedFrame {
            display: planes,
            before_ct: None,
        },
    })
}

/// A frame in XYB, RGB or Cb, Y, Cr planes, ready for the restoration filters and colour conversion.
struct PlanarFrame {
    header: FrameHeader,
    size: usize,
    patches: Option<Patches>,
    splines: Option<Splines>,
    noise: Option<NoiseParams>,
    base_correlation: (f32, f32),
    planes: [SamplePlane; 3],
    epf_sigma: Vec<f32>,
    epf_stride: usize,
    extra_channels: Vec<Channel>,
}

/// Decodes an XYB encoded modular frame: channels arrive as Y, X, B - Y and are scaled by the LF dequantisation factors.
fn decode_modular_xyb_frame(
    body: &[u8],
    at: usize,
    header: &ImageHeader,
    options: &DecodeOptions,
) -> Result<PlanarFrame> {
    let mut frame = decode_modular_frame(body, at, header, &options.limits, options.threads, options.partial)?;
    if frame.header.encoded_color_channels != 3 {
        return Err(Error::unsupported(CODEC, "XYB modular frame without 3 colour channels"));
    }
    let extra_channels = frame.channels.split_off(3);
    let lf = frame.lf_dequant;
    let (width, height) = (
        frame.header.coded_width() as usize,
        frame.header.coded_height() as usize,
    );
    let [y, x, b]: [Channel; 3] = frame
        .channels
        .try_into()
        .map_err(|_| Error::corrupt(CODEC, "colour channel count"))?;
    if [&x, &b]
        .iter()
        .any(|c| c.data.len() != y.data.len() || c.info.width != width || c.info.height != height)
        || y.info.width != width
        || y.info.height != height
    {
        return Err(Error::unsupported(CODEC, "XYB modular frame with subsampled channels"));
    }
    let plane = |factor: f32, values: Vec<f32>| SamplePlane {
        width,
        height,
        data: values.into_iter().map(|v| v * factor).collect(),
    };
    let plane_x = plane(lf.m_x / 128.0, x.data.iter().map(|&v| v as f32).collect());
    let plane_y = plane(lf.m_y / 128.0, y.data.iter().map(|&v| v as f32).collect());
    let plane_b = plane(
        lf.m_b / 128.0,
        b.data
            .iter()
            .zip(&y.data)
            .map(|(&b, &y)| b.saturating_add(y) as f32)
            .collect(),
    );
    Ok(PlanarFrame {
        header: frame.header,
        size: frame.size,
        patches: frame.patches,
        splines: frame.splines,
        noise: frame.noise,
        base_correlation: (0.0, 1.0),
        planes: [plane_x, plane_y, plane_b],
        epf_sigma: Vec::new(),
        epf_stride: 0,
        extra_channels,
    })
}

/// Decodes a modular frame that is not XYB encoded; the single channel of a gray image fills all three planes.
fn decode_modular_rgb_frame(
    body: &[u8],
    at: usize,
    header: &ImageHeader,
    options: &DecodeOptions,
) -> Result<PlanarFrame> {
    let mut frame = decode_modular_frame(body, at, header, &options.limits, options.threads, options.partial)?;
    let colours = frame.header.encoded_color_channels;
    let extra_channels = frame.channels.split_off(colours);
    let size = (
        frame.header.coded_width() as usize,
        frame.header.coded_height() as usize,
    );
    if frame.channels.iter().any(|c| (c.info.width, c.info.height) != size) {
        return Err(Error::unsupported(
            CODEC,
            "modular frame with subsampled colour channels",
        ));
    }
    let format = SampleFormat::of(&header.metadata.bit_depth);
    let planes = core::array::from_fn(|c| channel_plane(&frame.channels[c.min(colours - 1)], format, size));
    Ok(PlanarFrame {
        header: frame.header,
        size: frame.size,
        patches: frame.patches,
        splines: frame.splines,
        noise: frame.noise,
        base_correlation: (0.0, 1.0),
        planes,
        epf_sigma: Vec::new(),
        epf_stride: 0,
        extra_channels,
    })
}

/// Chroma plane stored at half size (`shift` is its (h, v) subsampling) upsampled to `width` x `height` with the 3/4, 1/4 triangle filter of JPEG.
fn upsample_chroma(plane: &SamplePlane, shift: (u32, u32), width: usize, height: usize) -> SamplePlane {
    let (src_w, src_h) = (
        if shift.0 > 0 { width.div_ceil(2) } else { width },
        if shift.1 > 0 { height.div_ceil(2) } else { height },
    );
    let mut wide = vec![0f32; width * src_h];
    for (row, out) in plane
        .data
        .chunks_exact(plane.width)
        .zip(wide.chunks_exact_mut(width))
        .take(src_h)
    {
        if shift.0 == 0 {
            out.copy_from_slice(&row[..width]);
            continue;
        }
        for i in 0..src_w {
            let (prev, cur, next) = (row[i.saturating_sub(1)], row[i], row[(i + 1).min(src_w - 1)]);
            out[2 * i] = 0.25 * prev + 0.75 * cur;
            if 2 * i + 1 < width {
                out[2 * i + 1] = 0.75 * cur + 0.25 * next;
            }
        }
    }
    if shift.1 == 0 {
        return SamplePlane {
            width,
            height,
            data: wide,
        };
    }
    let mut data = vec![0f32; width * height];
    for y in 0..src_h {
        let (above, cur, below) = (y.saturating_sub(1), y, (y + 1).min(src_h - 1));
        for x in 0..width {
            let c = wide[cur * width + x];
            data[2 * y * width + x] = 0.25 * wide[above * width + x] + 0.75 * c;
            if 2 * y + 1 < height {
                data[(2 * y + 1) * width + x] = 0.75 * c + 0.25 * wide[below * width + x];
            }
        }
    }
    SamplePlane { width, height, data }
}

/// Turns Cb, Y, Cr planes (0..1, Y offset by 128/255) into R, G, B in place.
fn ycbcr_to_rgb(planes: &mut [SamplePlane; 3]) {
    let [cb_plane, y_plane, cr_plane] = planes;
    for ((r, g), b) in cb_plane.data.iter_mut().zip(&mut y_plane.data).zip(&mut cr_plane.data) {
        let (cb, y, cr) = (*r, *g + 128.0 / 255.0, *b);
        *r = cr.mul_add(1.402, y);
        *g = cb.mul_add(-0.114 * 1.772 / 0.587, cr.mul_add(-0.299 * 1.402 / 0.587, y));
        *b = cb.mul_add(1.772, y);
    }
}

fn render_filtered_frame(
    body: &[u8],
    at: usize,
    image: &ImageHeader,
    options: &DecodeOptions,
    earlier: &Earlier,
    probe: &FrameHeader,
) -> Result<Rendered> {
    let meta = &image.metadata;
    let output = if meta.xyb_encoded {
        Some(OutputColour::new(&meta.colour, meta.tone_mapping.intensity_target)?)
    } else {
        None
    };
    let mut frame = match probe.encoding {
        Encoding::VarDct => {
            let f = decode_vardct_frame(
                body,
                at,
                image,
                &options.limits,
                options.threads,
                earlier.lf_frames.get(probe.lf_level as usize).and_then(Option::as_ref),
                options.partial,
            )?;
            let lf = f.lf_global;
            PlanarFrame {
                header: f.header,
                size: f.size,
                patches: lf.patches,
                splines: lf.splines,
                noise: lf.noise,
                base_correlation: (
                    lf.lf_correlation.base_correlation_x,
                    lf.lf_correlation.base_correlation_b,
                ),
                planes: f.planes,
                epf_sigma: f.epf_sigma,
                epf_stride: f.epf_stride,
                extra_channels: f.extra_channels,
            }
        }
        Encoding::Modular if meta.xyb_encoded => decode_modular_xyb_frame(body, at, image, options)?,
        Encoding::Modular => decode_modular_rgb_frame(body, at, image, options)?,
    };
    let fh = &frame.header;
    let (width, height) = (fh.coded_width() as usize, fh.coded_height() as usize);
    let shifts = channel_shifts(fh.jpeg_upsampling)?;
    if shifts.iter().any(|&shift| shift != (0, 0)) {
        for (plane, &shift) in frame.planes.iter_mut().zip(&shifts) {
            *plane = upsample_chroma(plane, shift, width, height);
        }
    }
    if let Some(weights) = &fh.restoration.gaborish {
        gaborish(&mut frame.planes, weights, width, height, options.threads);
    }
    if let Some(params) = fh.restoration.epf.as_ref().filter(|p| p.iterations > 0) {
        epf(
            &mut frame.planes,
            params,
            &frame.epf_sigma,
            frame.epf_stride,
            width,
            height,
            options.threads,
        );
    }
    let up = fh.upsampling;
    let size = fh.rendered_size();
    for plane in &mut frame.planes {
        tighten(plane, width, height);
    }
    let extras: Vec<SamplePlane> = frame
        .extra_channels
        .iter()
        .enumerate()
        .map(|(i, c)| extra_plane(c, i, fh, image, frame.patches.is_some(), options.threads))
        .collect();
    let gray_plain = !meta.xyb_encoded && image.colour_channels() == 1;
    let luma = usize::from(frame.header.do_ycbcr);
    let (mut planes, mut extras) = (frame.planes, extras);
    if let Some(patches) = &frame.patches {
        // The reference frames of a gray image that is not XYB encoded hold one colour plane.
        let drawn = if gray_plain { luma..luma + 1 } else { 0..3 };
        let mut all: Vec<SamplePlane> = planes[drawn.clone()].iter_mut().map(core::mem::take).collect();
        all.append(&mut extras);
        apply_patches(&mut all, patches, earlier.store, image)?;
        extras = all.split_off(drawn.len());
        for (plane, patched) in planes[drawn].iter_mut().zip(all) {
            *plane = patched;
        }
        if gray_plain && !frame.header.do_ycbcr {
            planes = core::array::from_fn(|_| planes[0].clone());
        }
    }
    if let Some(splines) = &frame.splines {
        splines.render(&mut planes, width, height, frame.base_correlation);
    }
    upsample_planes(&mut planes, up, size, &image.transform, options.threads);
    if let Some(params) = frame.noise.as_ref().filter(|p| p.has_any()) {
        let FrameCounts { visible, invisible } = earlier.counts.including(&frame.header);
        let group_dim = frame.header.group_dim() as usize;
        let noise = synthesize(size.0, size.1, group_dim, visible, invisible, options.threads);
        add_noise(&mut planes, &noise, params, frame.base_correlation);
    }
    upsample_planes(&mut extras, up, size, &image.transform, options.threads);
    let before_ct = (frame.header.save_before_ct || frame.header.frame_type == FrameType::LfFrame)
        .then(|| planes.iter().cloned().chain(extras.iter().cloned()).collect());
    if let Some(output) = &output {
        xyb_to_linear_rgb(
            &mut planes,
            &image.transform,
            meta.tone_mapping.intensity_target,
            options.threads,
        )?;
        output.apply(&mut planes, options.threads);
    } else if frame.header.do_ycbcr {
        ycbcr_to_rgb(&mut planes);
    }
    let keep_gray = |all: Vec<SamplePlane>| {
        if gray_plain {
            all.into_iter().take(1).collect()
        } else {
            all
        }
    };
    let before_ct = before_ct.map(|all: Vec<SamplePlane>| {
        if gray_plain && frame.header.frame_type != FrameType::LfFrame {
            all.into_iter()
                .skip(luma)
                .take(1)
                .chain(extras.iter().cloned())
                .collect()
        } else {
            all
        }
    });
    let mut display: Vec<SamplePlane> = keep_gray(planes.into_iter().collect());
    display.extend(extras);
    Ok(Rendered {
        header: frame.header,
        size: frame.size,
        frame: RenderedFrame { display, before_ct },
    })
}

/// Converts the visible canvas (colour channels then extra channels as 0..1 floats in the output encoding) to an `Image`.
/// Colour type of the output and the canvas plane behind each of its channels.
fn canvas_layout(image: &ImageHeader) -> (ColorType, Vec<usize>) {
    let meta = &image.metadata;
    let colour = image.colour_channels();
    let alpha_index = meta
        .extra_channels
        .iter()
        .position(|e| e.kind == ec_type::ALPHA && e.dim_shift == 0);
    let color = match (colour == 1, alpha_index.is_some()) {
        (true, false) => ColorType::Gray,
        (true, true) => ColorType::GrayAlpha,
        (false, false) => ColorType::Rgb,
        (false, true) => ColorType::Rgba,
    };
    let colour_planes = if meta.xyb_encoded { 3 } else { colour };
    (
        color,
        (0..colour).chain(alpha_index.map(|i| colour_planes + i)).collect(),
    )
}

/// Writes channel `out` of every `N`-channel pixel of `chunk` (which starts at sample `start`) from `plane`, rounded to `max`.
fn quantise_channel<const N: usize, T: Copy>(
    chunk: &mut [T],
    plane: &[f32],
    out: usize,
    max: f32,
    to_sample: impl Fn(f32) -> T,
) {
    for (pixel, &v) in chunk.as_chunks_mut::<N>().0.iter_mut().zip(plane) {
        pixel[out] = to_sample(v.clamp(0.0, 1.0) * max + 0.5);
    }
}

fn quantise_planes<T: Copy + Default + Send>(
    canvas: &[SamplePlane],
    wanted: &[usize],
    pixels: usize,
    max: f32,
    threads: usize,
    to_sample: impl Fn(f32) -> T + Sync,
) -> Result<Vec<T>> {
    let channels = wanted.len();
    let mut samples = vec![T::default(); pixels * channels];
    for (out, &index) in wanted.iter().enumerate() {
        let plane = canvas
            .get(index)
            .ok_or_else(|| Error::corrupt(CODEC, "missing channel"))?;
        if plane.data.len() != pixels {
            return Err(Error::corrupt(CODEC, "channel size"));
        }
        let band = 16_384;
        for_each_chunk_mut(&mut samples, band * channels, threads, |n, chunk| {
            let plane = &plane.data[n * band..];
            match channels {
                1 => quantise_channel::<1, T>(chunk, plane, out, max, &to_sample),
                2 => quantise_channel::<2, T>(chunk, plane, out, max, &to_sample),
                3 => quantise_channel::<3, T>(chunk, plane, out, max, &to_sample),
                _ => quantise_channel::<4, T>(chunk, plane, out, max, &to_sample),
            }
        });
    }
    Ok(samples)
}

fn output_bits(image: &ImageHeader) -> u8 {
    image.metadata.bit_depth.bits_per_sample.clamp(1, 16) as u8
}

fn canvas_to_image(canvas: &[SamplePlane], image: &ImageHeader, threads: usize) -> Result<Image> {
    let bits = output_bits(image);
    let max = ((1u32 << bits) - 1) as f32;
    let (color, wanted) = canvas_layout(image);
    let pixels = image.size.width as usize * image.size.height as usize;
    let (width, height) = (image.size.width, image.size.height);
    let pixels = if bits <= 8 {
        Pixels::U8(quantise_planes(canvas, &wanted, pixels, max, threads, |v| v as u8)?)
    } else {
        Pixels::U16(quantise_planes(canvas, &wanted, pixels, max, threads, |v| v as u16)?)
    };
    Image::new(width, height, bits, color, pixels)
}

fn canvas_to_float(canvas: &[SamplePlane], image: &ImageHeader) -> Result<FloatImage> {
    let (color, wanted) = canvas_layout(image);
    let channels = color.channels();
    let pixels = image.size.width as usize * image.size.height as usize;
    let mut samples = vec![0f32; pixels * channels];
    for (out, index) in wanted.into_iter().enumerate() {
        let plane = canvas
            .get(index)
            .ok_or_else(|| Error::corrupt(CODEC, "missing channel"))?;
        if plane.data.len() != pixels {
            return Err(Error::corrupt(CODEC, "channel size"));
        }
        for (pixel, &v) in samples.chunks_exact_mut(channels).zip(&plane.data) {
            pixel[out] = v;
        }
    }
    FloatImage::new(image.size.width, image.size.height, color, samples)
}

fn orient_float(image: &FloatImage, orientation: crate::ops::Orientation) -> Result<FloatImage> {
    use crate::ops::Orientation::{
        FlipHorizontal, FlipVertical, Normal, Rotate90, Rotate180, Rotate270, Transpose, Transverse,
    };
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    let (out_w, out_h) = if matches!(orientation, Transpose | Rotate90 | Transverse | Rotate270) {
        (h, w)
    } else {
        (w, h)
    };
    let source = |x: usize, y: usize| match orientation {
        Normal => (x, y),
        FlipHorizontal => (w - 1 - x, y),
        Rotate180 => (w - 1 - x, h - 1 - y),
        FlipVertical => (x, h - 1 - y),
        Transpose => (y, x),
        Rotate90 => (y, h - 1 - x),
        Transverse => (w - 1 - y, h - 1 - x),
        Rotate270 => (w - 1 - y, x),
    };
    let mut data = Vec::with_capacity(image.data().len());
    for y in 0..out_h {
        for x in 0..out_w {
            let (sx, sy) = source(x, y);
            let at = (sy * w + sx) * c;
            data.extend_from_slice(&image.data()[at..at + c]);
        }
    }
    FloatImage::new(out_w as u32, out_h as u32, image.color(), data)
}

/// Upsamples `data` (`width` x `height`) by `factor` and crops the result to `out_w` x `out_h`.
fn upsample_cropped(
    data: &[f32],
    width: usize,
    height: usize,
    factor: u32,
    out_w: usize,
    out_h: usize,
    transform: &CustomTransformData,
    threads: usize,
) -> Vec<f32> {
    let (up, up_w, _) = upsample(data, width, height, factor, transform, threads);
    let mut out = Vec::with_capacity(out_w * out_h);
    for row in up.chunks_exact(up_w).take(out_h) {
        out.extend_from_slice(&row[..out_w]);
    }
    out
}

/// Upsamples an integer channel in place to `out_w` x `out_h`; does nothing for factor 1.
fn upsample_channel(
    channel: &mut Channel,
    factor: u32,
    out_w: usize,
    out_h: usize,
    transform: &CustomTransformData,
    threads: usize,
) {
    if factor <= 1 {
        return;
    }
    let (w, h) = (channel.info.width, channel.info.height);
    let src: Vec<f32> = channel.data.iter().map(|&v| v as f32).collect();
    let up = upsample_cropped(&src, w, h, factor, out_w, out_h, transform, threads);
    channel.data = up.iter().map(|&v| v.round() as i32).collect();
    channel.info = ChannelInfo::new(out_w, out_h);
}

/// Upsamples every colour channel and the alpha-capable extra channels of a modular frame to the frame size.
fn upsample_channels(
    channels: &mut [Channel],
    colour_count: usize,
    up: u32,
    ec_up: &[u32],
    dim_shifts: &[u32],
    size: (usize, usize),
    transform: &CustomTransformData,
    threads: usize,
) {
    for (i, channel) in channels.iter_mut().enumerate() {
        let factor = if i < colour_count {
            up
        } else if dim_shifts[i - colour_count] == 0 {
            ec_up[i - colour_count]
        } else {
            1
        };
        upsample_channel(channel, factor, size.0, size.1, transform, threads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Limits, Scale,
        codecs::jxl_enc::{BitDepth, ColorSpace, EncoderOptions, JxlSimpleEncoder},
    };

    #[test]
    fn own_encoder_output_round_trips_through_decode_still() {
        let (w, h) = (17usize, 11usize);
        let data: Vec<u8> = (0..w * h * 4).map(|i| ((i * 7) % 251) as u8).collect();
        let mut file = Vec::new();
        JxlSimpleEncoder::new(&data, EncoderOptions::new(w, h, ColorSpace::RGBA, BitDepth::Eight))
            .encode(&mut file)
            .unwrap();
        let options = DecodeOptions {
            scale: Scale::default(),
            limits: Limits::default(),
            threads: 1,
            partial: false,
            ..Default::default()
        };
        let image = decode_still(&file, &options).unwrap();
        assert_eq!((image.width() as usize, image.height() as usize), (w, h));
        assert_eq!(image.color(), ColorType::Rgba);
        match image.pixels() {
            crate::Pixels::U8(v) => assert_eq!(v, &data),
            crate::Pixels::U16(_) => panic!("8-bit image expected"),
        }
    }
}
