//! AVIF encoder: the picture becomes one AV1 still (4:4:4 or monochrome, full range BT.601) from the vendored rav1e, an alpha
//! channel a second monochrome AV1 still, both stored by `mux`.

use super::mux::{self, Av1Item};
use crate::{
    ColorType, Error, Image, Result,
    rav1e::{
        Frame, Pixel,
        config::{Config, EncoderConfig, SpeedSettings},
        data::{EncoderStatus, FrameType},
        prelude::{
            ChromaSamplePosition, ChromaSampling, ColorDescription, ColorPrimaries, Context, MatrixCoefficients,
            PixelRange, Rational, TransferCharacteristics, Tune,
        },
    },
};

const CODEC: &str = "avif";
const MIN_TILE_SIDE: usize = 128;
const BT601_KR: f32 = 0.299;
const BT601_KB: f32 = 0.114;

/// Settings of [`Image::encode`](crate::Image::encode) with `Encode::Avif`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Options {
    pub quality: u8,
    pub speed: u8,
    pub alpha_quality: u8,
    pub bits: u8,
    pub threads: usize,
}

struct Av1Stream {
    payload: Vec<u8>,
    config: Vec<u8>,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidArgument(message.into())
}

fn encode_failed(what: &str, status: impl core::fmt::Debug) -> Error {
    Error::Unsupported {
        codec: CODEC,
        message: format!("AV1 encoder failed ({what}): {status:?}"),
    }
}

/// Quality 1-100 to the AV1 quantizer index scale 0-255 (lower is better), the curve of ravif.
fn quality_to_quantizer(quality: u8) -> usize {
    let q = f32::from(quality) / 100.0;
    let x = if q >= 0.82 {
        (1.0 - q) * 2.6
    } else if q > 0.25 {
        q.mul_add(-0.5, 1.0 - 0.125)
    } else {
        1.0 - q
    };
    (x * 255.0).round() as usize
}

fn scale_sample(value: u16, max: u32, target: u32) -> u16 {
    ((u32::from(value) * target + max / 2) / max) as u16
}

/// Planes at the coded depth: gray as one plane, colour as Y, Cb, Cr; the alpha plane apart (`None` when all opaque).
fn coded_planes(image: &Image, bits: u8) -> (Vec<Vec<u16>>, Option<Vec<u16>>) {
    let max = u32::from(image.max_value()).max(1);
    let target = (1u32 << bits) - 1;
    let channels = image.planes();
    let scaled = |plane: &[u16]| {
        plane
            .iter()
            .map(|&v| scale_sample(v, max, target))
            .collect::<Vec<u16>>()
    };

    let (color, alpha) = match image.color() {
        ColorType::Gray => (&channels[..1], None),
        ColorType::GrayAlpha => (&channels[..1], Some(&channels[1])),
        ColorType::Rgb => (&channels[..3], None),
        ColorType::Rgba | ColorType::Cmyk => (&channels[..3], Some(&channels[3])),
    };
    let alpha = alpha
        .filter(|plane| plane.iter().any(|&v| u32::from(v) != max))
        .map(|plane| scaled(plane));
    if color.len() == 1 {
        return (vec![scaled(&color[0])], alpha);
    }

    let scale = target as f32 / max as f32;
    let half = (target as f32 / 2.0).round();
    let kg = 1.0 - BT601_KR - BT601_KB;
    let count = color[0].len();
    let (mut y, mut cb, mut cr) = (
        Vec::with_capacity(count),
        Vec::with_capacity(count),
        Vec::with_capacity(count),
    );
    for i in 0..count {
        let (r, g, b) = (
            f32::from(color[0][i]) * scale,
            f32::from(color[1][i]) * scale,
            f32::from(color[2][i]) * scale,
        );
        let luma = BT601_KR * r + kg * g + BT601_KB * b;
        y.push(luma.round() as u16);
        cb.push(
            ((b - luma) * (0.5 / (1.0 - BT601_KB)) + half)
                .round()
                .clamp(0.0, target as f32) as u16,
        );
        cr.push(
            ((r - luma) * (0.5 / (1.0 - BT601_KR)) + half)
                .round()
                .clamp(0.0, target as f32) as u16,
        );
    }
    (vec![y, cb, cr], alpha)
}

fn fill_frame<P: Pixel>(frame: &mut Frame<P>, planes: &[Vec<u16>], width: usize) {
    let bytes_per_sample = core::mem::size_of::<P>();
    for (target, source) in frame.planes.iter_mut().zip(planes) {
        let bytes: Vec<u8> = if bytes_per_sample == 1 {
            source.iter().map(|&v| v as u8).collect()
        } else {
            source.iter().flat_map(|v| v.to_le_bytes()).collect()
        };
        target.copy_from_raw_u8(&bytes, width * bytes_per_sample, bytes_per_sample);
    }
}

fn tuned_speed(speed: u8) -> SpeedSettings {
    let mut settings = SpeedSettings::from_preset(speed);
    settings.multiref = false;
    settings.rdo_lookahead_frames = 1;
    settings.scene_detection_mode = crate::rav1e::prelude::SceneDetectionSpeed::None;
    settings.motion.include_near_mvs = false;
    settings
}

struct StreamSpec<'a> {
    width: usize,
    height: usize,
    bits: u8,
    quantizer: usize,
    speed: u8,
    threads: usize,
    chroma: ChromaSampling,
    color: Option<ColorDescription>,
    planes: &'a [Vec<u16>],
}

fn encode_stream<P: Pixel>(spec: &StreamSpec) -> Result<Av1Stream> {
    let tiles = spec
        .threads
        .min(spec.width * spec.height / (MIN_TILE_SIDE * MIN_TILE_SIDE))
        .max(1);
    let mut encoder = EncoderConfig::with_speed_preset(spec.speed);
    encoder.width = spec.width;
    encoder.height = spec.height;
    encoder.time_base = Rational::new(1, 1);
    encoder.bit_depth = usize::from(spec.bits);
    encoder.chroma_sampling = spec.chroma;
    encoder.chroma_sample_position = ChromaSamplePosition::Unknown;
    encoder.pixel_range = PixelRange::Full;
    encoder.color_description = spec.color;
    encoder.still_picture = true;
    encoder.min_key_frame_interval = 0;
    encoder.max_key_frame_interval = 0;
    encoder.quantizer = spec.quantizer;
    encoder.min_quantizer = spec.quantizer.min(255) as u8;
    encoder.tune = Tune::Psychovisual;
    encoder.tiles = tiles;
    encoder.speed_settings = tuned_speed(spec.speed);

    let mut context: Context<P> = Config::new()
        .with_encoder_config(encoder)
        .with_threads(spec.threads)
        .new_context()
        .map_err(|e| invalid(format!("AV1 configuration: {e}")))?;
    let mut frame = context.new_frame();
    fill_frame(&mut frame, spec.planes, spec.width);
    context.send_frame(frame).map_err(|e| encode_failed("send", e))?;
    context.flush();

    let mut payload = Vec::new();
    loop {
        match context.receive_packet() {
            Ok(mut packet) if packet.frame_type == FrameType::KEY => payload.append(&mut packet.data),
            Ok(_) | Err(EncoderStatus::Encoded) => {}
            Err(EncoderStatus::LimitReached) => break,
            Err(status) => return Err(encode_failed("receive", status)),
        }
    }
    if payload.is_empty() {
        return Err(encode_failed("receive", "no key frame came out"));
    }
    Ok(Av1Stream {
        payload,
        config: context.container_sequence_header(),
    })
}

fn encode_planes(spec: &StreamSpec) -> Result<Av1Stream> {
    if spec.bits == 8 {
        encode_stream::<u8>(spec)
    } else {
        encode_stream::<u16>(spec)
    }
}

pub(crate) fn encode(image: &Image, options: Options) -> Result<Vec<u8>> {
    if !(1..=100).contains(&options.quality) || !(1..=100).contains(&options.alpha_quality) {
        return Err(invalid("AVIF quality is 1 to 100"));
    }
    if !(1..=10).contains(&options.speed) {
        return Err(invalid("AVIF speed is 1 (slowest) to 10"));
    }
    if options.bits != 8 && options.bits != 10 {
        return Err(invalid("AVIF encodes 8 or 10 bits"));
    }
    let (width, height) = (image.width() as usize, image.height() as usize);
    let threads = crate::threading::resolve(options.threads);
    let (planes, alpha) = coded_planes(image, options.bits);
    let monochrome = planes.len() == 1;
    let matrix = MatrixCoefficients::BT601;
    let color_spec = StreamSpec {
        width,
        height,
        bits: options.bits,
        quantizer: quality_to_quantizer(options.quality),
        speed: options.speed,
        threads,
        chroma: if monochrome {
            ChromaSampling::Cs400
        } else {
            ChromaSampling::Cs444
        },
        color: Some(ColorDescription {
            color_primaries: ColorPrimaries::BT709,
            transfer_characteristics: TransferCharacteristics::SRGB,
            matrix_coefficients: matrix,
        }),
        planes: &planes,
    };
    let alpha_planes = alpha.map(|plane| vec![plane]);
    let (color, alpha) = std::thread::scope(|scope| {
        let alpha_job = alpha_planes.as_ref().map(|planes| {
            let spec = StreamSpec {
                quantizer: quality_to_quantizer(options.alpha_quality),
                chroma: ChromaSampling::Cs400,
                color: None,
                planes,
                ..color_spec
            };
            scope.spawn(move || encode_planes(&spec))
        });
        let color = encode_planes(&color_spec);
        let alpha = alpha_job.map(|job| {
            job.join()
                .unwrap_or_else(|_| Err(encode_failed("alpha", "thread panicked")))
        });
        (color, alpha)
    });
    let (color, alpha) = (color?, alpha.transpose()?);

    let color_item = Av1Item {
        av1c: &color.config,
        payload: &color.payload,
        bits: options.bits,
        channels: planes.len() as u8,
    };
    let alpha_item = alpha.as_ref().map(|stream| Av1Item {
        av1c: &stream.config,
        payload: &stream.payload,
        bits: options.bits,
        channels: 1,
    });
    Ok(mux::write(
        image.width(),
        image.height(),
        &color_item,
        alpha_item.as_ref(),
    ))
}
