//! AVIF encoder: the picture becomes one AV1 still (YCbCr or monochrome, full range BT.601) from the vendored rav1e, an alpha
//! channel a second monochrome AV1 still, both stored by `mux`.

use super::{
    mux::{self, Av1Stream, Picture},
    planes::{CodedPlanes, Plane, coded_planes},
};
use crate::{
    AvifAlpha, Encode, Error, Image, Result, Subsampling,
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

/// Settings of [`Image::encode`](crate::Image::encode) with `Encode::Avif` and `Encode::AvifWith`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Options {
    pub quality: u8,
    pub speed: u8,
    pub alpha_quality: u8,
    pub bits: u8,
    pub subsampling: Subsampling,
    pub alpha: AvifAlpha,
    pub threads: usize,
}

impl Options {
    /// `None` for the other encoders.
    pub fn new(how: Encode, threads: usize) -> Option<Self> {
        let (quality, speed, alpha_quality, bits, subsampling, alpha) = match how {
            Encode::Avif {
                quality,
                speed,
                alpha_quality,
                bits,
            } => (
                quality,
                speed,
                alpha_quality,
                bits,
                Subsampling::S444,
                AvifAlpha::Straight,
            ),
            Encode::AvifWith {
                quality,
                speed,
                alpha_quality,
                bits,
                subsampling,
                alpha,
            } => (quality, speed, alpha_quality, bits, subsampling, alpha),
            _ => return None,
        };
        Some(Self {
            quality,
            speed,
            alpha_quality,
            bits,
            subsampling,
            alpha,
            threads,
        })
    }

    pub fn check(&self) -> Result<()> {
        if !(1..=100).contains(&self.quality) || !(1..=100).contains(&self.alpha_quality) {
            return Err(invalid("AVIF quality is 1 to 100"));
        }
        if !(1..=10).contains(&self.speed) {
            return Err(invalid("AVIF speed is 1 (slowest) to 10"));
        }
        if !matches!(self.bits, 8 | 10 | 12) {
            return Err(invalid("AVIF encodes 8, 10 or 12 bits"));
        }
        Ok(())
    }
}

pub(super) fn invalid(message: impl Into<String>) -> Error {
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

fn fill_frame<P: Pixel>(frame: &mut Frame<P>, planes: &[Plane]) {
    let bytes_per_sample = core::mem::size_of::<P>();
    for (target, source) in frame.planes.iter_mut().zip(planes) {
        let bytes: Vec<u8> = if bytes_per_sample == 1 {
            source.samples.iter().map(|&v| v as u8).collect()
        } else {
            source.samples.iter().flat_map(|v| v.to_le_bytes()).collect()
        };
        target.copy_from_raw_u8(&bytes, source.width * bytes_per_sample, bytes_per_sample);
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

#[derive(Clone, Copy)]
struct StreamSpec<'a> {
    width: usize,
    height: usize,
    bits: u8,
    quantizer: usize,
    speed: u8,
    threads: usize,
    chroma: ChromaSampling,
    color: Option<ColorDescription>,
    planes: &'a [Plane],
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
    fill_frame(&mut frame, spec.planes);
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

/// The colour stream and the one of the alpha channel, of checked `options`.
pub(super) fn encode_streams(
    (width, height): (usize, usize),
    CodedPlanes { color: planes, alpha }: CodedPlanes,
    options: &Options,
) -> Result<(Av1Stream, Option<Av1Stream>)> {
    let threads = crate::threading::resolve(options.threads);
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
            match options.subsampling {
                Subsampling::S444 => ChromaSampling::Cs444,
                Subsampling::S422 => ChromaSampling::Cs422,
                Subsampling::S420 => ChromaSampling::Cs420,
            }
        },
        color: Some(ColorDescription {
            color_primaries: ColorPrimaries::BT709,
            transfer_characteristics: TransferCharacteristics::SRGB,
            matrix_coefficients: matrix,
        }),
        planes: &planes,
    };
    let alpha_planes = alpha.map(|plane| vec![plane]);
    let mut specs = vec![color_spec];
    specs.extend(alpha_planes.as_ref().map(|planes| StreamSpec {
        quantizer: quality_to_quantizer(options.alpha_quality),
        chroma: ChromaSampling::Cs400,
        color: None,
        planes,
        ..color_spec
    }));
    let mut streams = crate::threading::map_parallel(&specs, threads, encode_planes).into_iter();
    let color = streams
        .next()
        .unwrap_or_else(|| Err(encode_failed("colour", "no stream")))?;
    Ok((color, streams.next().transpose()?))
}

pub(super) fn write_file(picture: &Picture) -> Result<Vec<u8>> {
    mux::write(picture).ok_or_else(|| Error::Unsupported {
        codec: CODEC,
        message: "the file would be larger than 4 GiB".into(),
    })
}

pub(crate) fn encode(image: &Image, how: Encode, threads: usize) -> Result<Vec<u8>> {
    let options = Options::new(how, threads).ok_or_else(|| invalid("not an AVIF encoder"))?;
    options.check()?;
    let planes = coded_planes(image, options.bits, options.subsampling, options.alpha);
    let color_channels = planes.color.len() as u8;
    let size = (image.width() as usize, image.height() as usize);
    let (color, alpha) = encode_streams(size, planes, &options)?;
    write_file(&Picture {
        cell: (image.width(), image.height()),
        color: core::slice::from_ref(&color),
        alpha: alpha.as_slice(),
        columns: 1,
        bits: options.bits,
        color_channels,
        premultiplied: options.alpha == AvifAlpha::Premultiplied,
    })
}
