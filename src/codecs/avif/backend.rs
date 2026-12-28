use crate::{
    codecs::{
        avif::config::Av1Config,
        heif::{ChromaFormat, CodecBackend, ColorInfo, Error, FourCc, Result, SequenceDecoder, YuvImage},
    },
    rav1d::{
        Rav1dError,
        include::dav1d::headers::Rav1dPixelLayout,
        rust_api::{Decoder, Picture, PlanarImageComponent, Settings},
    },
    threading::CAN_SPAWN,
};

/// AV1 still-picture backend on top of the vendored rav1d decoder.
#[derive(Debug, Clone, Copy)]
pub struct Av1Backend {
    /// rav1d worker threads; 1 keeps the decode on the calling thread, 0 lets rav1d pick.
    pub threads: u32,
    /// Largest accepted frame in luma samples (rav1d rejects larger sequence headers before allocating).
    pub max_pixels: u32,
}

impl Default for Av1Backend {
    fn default() -> Self {
        Self {
            threads: 1,
            max_pixels: 1 << 27,
        }
    }
}

fn map_err(e: Rav1dError) -> Error {
    match e {
        Rav1dError::OutOfMemory => Error::LimitExceeded("AV1 decoder allocation"),
        Rav1dError::InvalidArgument | Rav1dError::OutOfRange | Rav1dError::Other => Error::Invalid("AV1 bitstream"),
        Rav1dError::UnsupportedBitstream => Error::Unsupported("AV1 stream feature"),
        Rav1dError::NoEntity | Rav1dError::TryAgain => Error::Invalid("AV1 decoder produced no picture"),
    }
}

impl Av1Backend {
    fn worker_threads(self) -> u32 {
        if CAN_SPAWN { self.threads } else { 1 }
    }
}

impl CodecBackend for Av1Backend {
    fn handles(&self, item_type: FourCc) -> bool {
        &item_type == b"av01"
    }

    fn sequence_decoder<'b>(&'b self, config: &[u8]) -> Result<Box<dyn SequenceDecoder + 'b>> {
        let config = Av1Config::parse(config)?;
        let mut settings = Settings::new();
        settings.set_n_threads(self.worker_threads());
        settings.set_max_frame_delay(1);
        settings.set_all_layers(false);
        settings.set_frame_size_limit(self.max_pixels);
        Ok(Box::new(Av1Sequence {
            decoder: Decoder::with_settings(&settings).map_err(map_err)?,
            config_obus: Some(config.config_obus.to_vec()),
        }))
    }

    fn decode(&self, config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        let config = Av1Config::parse(config)?;
        if payload.is_empty() {
            return Err(Error::Invalid("empty AV1 item"));
        }
        let mut settings = Settings::new();
        settings.set_n_threads(self.worker_threads());
        settings.set_all_layers(false);
        settings.set_frame_size_limit(self.max_pixels);
        let mut decoder = Decoder::with_settings(&settings).map_err(map_err)?;
        let mut data = Vec::with_capacity(config.config_obus.len() + payload.len());
        data.extend_from_slice(config.config_obus);
        data.extend_from_slice(payload);
        let picture = match decoder.send_data(data.into_boxed_slice(), None, None, None) {
            Ok(()) | Err(Rav1dError::TryAgain) => next_picture(&mut decoder, payload.len()),
            Err(e) => Err(map_err(e)),
        };
        let picture = match picture {
            Err(e) if self.worker_threads() > 1 => picture_before_damage(&mut decoder).ok_or(e),
            picture => picture,
        };
        picture_to_yuv(&picture?)
    }
}

/// The picture that worker threads were still decoding when the data behind it turned out to be damaged; a single thread
/// returns the picture before it reads on.
fn picture_before_damage(decoder: &mut Decoder) -> Option<Picture> {
    // the first call only looks for a finished picture, the second one waits for it
    decoder.get_picture().or_else(|_| decoder.get_picture()).ok()
}

/// The next shown picture. Each `TryAgain` either consumes more pending data or means the stream holds no picture; the
/// cap keeps a stream that never yields one from spinning forever.
fn next_picture(decoder: &mut Decoder, payload_len: usize) -> Result<Picture> {
    let mut budget = 64 + payload_len;
    loop {
        match decoder.get_picture() {
            Ok(p) => return Ok(p),
            Err(Rav1dError::TryAgain) => {
                budget = budget
                    .checked_sub(1)
                    .ok_or(Error::Invalid("AV1 item holds no picture"))?;
                decoder
                    .send_pending_data()
                    .map_err(|_| Error::Invalid("AV1 item holds no picture"))?;
            }
            Err(e) => return Err(map_err(e)),
        }
    }
}

/// Samples of an AV1 image sequence through one decoder, so inter frames find their references.
struct Av1Sequence {
    decoder: Decoder,
    config_obus: Option<Vec<u8>>,
}

impl SequenceDecoder for Av1Sequence {
    fn decode(&mut self, payload: &[u8]) -> Result<YuvImage> {
        if payload.is_empty() {
            return Err(Error::Invalid("empty AV1 sample"));
        }
        let mut data = self.config_obus.take().unwrap_or_default();
        data.extend_from_slice(payload);
        match self.decoder.send_data(data.into_boxed_slice(), None, None, None) {
            Ok(()) | Err(Rav1dError::TryAgain) => {}
            Err(e) => return Err(map_err(e)),
        }
        picture_to_yuv(&next_picture(&mut self.decoder, payload.len())?)
    }
}

fn picture_to_yuv(p: &Picture) -> Result<YuvImage> {
    let chroma = match p.pixel_layout() {
        Rav1dPixelLayout::I400 => ChromaFormat::Monochrome,
        Rav1dPixelLayout::I420 => ChromaFormat::Yuv420,
        Rav1dPixelLayout::I422 => ChromaFormat::Yuv422,
        Rav1dPixelLayout::I444 => ChromaFormat::Yuv444,
    };
    let bit_depth = u8::try_from(p.bit_depth()).map_err(|_| Error::Invalid("AV1 bit depth"))?;
    let mut yuv = YuvImage::new(p.width(), p.height(), bit_depth, chroma)?;
    let planes = if chroma == ChromaFormat::Monochrome { 1 } else { 3 };
    for idx in 0..planes {
        let comp = PlanarImageComponent::try_from(idx).map_err(|_| Error::Invalid("plane index"))?;
        let (w, h) = yuv.plane_dims(idx);
        let stride = p.stride(comp) as usize;
        let src = p.plane(comp);
        let dst = yuv.planes.get_mut(idx).ok_or(Error::Invalid("plane index"))?;
        for y in 0..h {
            let row = src.get(y * stride..).ok_or(Error::Invalid("AV1 plane too small"))?;
            let out = dst.get_mut(y * w..(y + 1) * w).ok_or(Error::Invalid("plane size"))?;
            if bit_depth == 8 {
                for (o, s) in out.iter_mut().zip(row) {
                    *o = u16::from(*s);
                }
            } else {
                for (o, s) in out.iter_mut().zip(row.as_chunks::<2>().0.iter()) {
                    *o = u16::from_le_bytes(*s);
                }
            }
        }
    }
    yuv.color = ColorInfo {
        primaries: 2,
        transfer: 2,
        matrix: u16::try_from(p.matrix_coefficients_code()).unwrap_or(2),
        full_range: p.color_range_is_full(),
    };
    Ok(yuv)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codecs::heif::{Container, Limits, Property};

    #[test]
    fn damage_behind_the_picture_does_not_depend_on_the_threads() {
        // an OBU of type frame that claims 16383 bytes
        const CUT_FRAME: [u8; 3] = [0x32, 0xFF, 0x7F];
        let file = include_bytes!("../../../tests/avif_fixtures/encoded/gradient_33x17.avif");
        let container = Container::parse(file, Limits::default()).unwrap();
        let item = container.primary().unwrap();
        let config = container.find_property(item, |p| match p {
            Property::CodecConfig { data, .. } => Some(data.clone()),
            _ => None,
        });
        let config = config.unwrap();
        let mut payload = container.item_data(item).unwrap().to_vec();
        let whole = Av1Backend::default().decode(&config, &payload).unwrap();
        payload.extend(CUT_FRAME);
        for threads in [1, 2, 8] {
            let backend = Av1Backend {
                threads,
                ..Av1Backend::default()
            };
            assert!(
                backend.decode(&config, &payload).unwrap().planes == whole.planes,
                "{threads} threads"
            );
        }
    }
}
