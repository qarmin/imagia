use imgalifier::dicom::{FrameShape, TransferSyntax, decode_frame};
use imgalifier::ops::{Filter, to_8bit};
use imgalifier::{ColorType, Decode, Encode, Image};

use crate::encoder::Encoder;

/// The picture an encoder was given after `fit_and_encode` adapted it, and the encoded file.
pub struct Fitted {
    pub image: Image,
    pub bytes: Vec<u8>,
    /// What was changed to make the encoder accept it, empty when nothing.
    pub note: String,
}

enum Shape {
    Exact(u32, u32),
    MaxSide(u32),
}

fn shape(encoder: Encoder) -> Option<Shape> {
    match encoder {
        Encoder::Hrz => Some(Shape::Exact(256, 240)),
        Encoder::Scr | Encoder::Msx => Some(Shape::Exact(256, 192)),
        Encoder::ArtStudio | Encoder::Doodle | Encoder::Degas | Encoder::DegasPacked | Encoder::Neochrome => {
            Some(Shape::Exact(320, 200))
        }
        Encoder::MacPaint => Some(Shape::Exact(576, 720)),
        Encoder::Icns => Some(Shape::Exact(256, 256)),
        Encoder::Ico | Encoder::IcoPng | Encoder::Cur => Some(Shape::MaxSide(256)),
        Encoder::Otb => Some(Shape::MaxSide(255)),
        _ => None,
    }
}

fn reshape(image: &Image, encoder: Encoder) -> anyhow::Result<Option<Image>> {
    if encoder == Encoder::Koala {
        let two_colours = image
            .resize(160, 200, Filter::Lanczos3)?
            .dither_bilevel()?
            .convert_bits(8)?;
        return Ok(Some(two_colours.to_color(ColorType::Rgb).resize_nearest(320, 200)?));
    }
    let resized = match shape(encoder) {
        Some(Shape::Exact(w, h)) if (image.width(), image.height()) != (w, h) => {
            image.resize(w, h, Filter::Lanczos3)?
        }
        Some(Shape::MaxSide(side)) if image.width().max(image.height()) > side => {
            image.resize_to_fit(side, side, Filter::Lanczos3)?
        }
        _ => return Ok(None),
    };
    Ok(Some(resized))
}

type Variant = (&'static str, fn(&Image) -> imgalifier::Result<Image>);

const VARIANTS: [Variant; 7] = [
    ("8-bit", |i| Ok(to_8bit(i))),
    ("8-bit rgb", |i| Ok(to_8bit(i).to_color(ColorType::Rgb))),
    ("8-bit rgba", |i| Ok(to_8bit(i).to_color(ColorType::Rgba))),
    ("256 colours", quantize),
    ("8-bit gray", |i| Ok(to_8bit(i).to_color(ColorType::Gray))),
    ("1-bit", Image::dither_bilevel),
    ("2 colours rgb", |i| {
        Ok(i.dither_bilevel()?.convert_bits(8)?.to_color(ColorType::Rgb))
    }),
];

fn quantize(image: &Image) -> imgalifier::Result<Image> {
    let gif = to_8bit(image)
        .to_color(ColorType::Rgb)
        .encode(Encode::GifQuantized { dither: true })?;
    Ok(imgalifier::decode(&gif)?.to_color(ColorType::Rgb))
}

/// Encodes `image`, and when the encoder refuses it, the nearest variant it accepts: the size some formats require,
/// then fewer bits, other channel layouts, fewer colours. The error is the one of the unchanged picture.
pub fn fit_and_encode(image: &Image, encoder: Encoder, how: Encode, threads: usize) -> anyhow::Result<Fitted> {
    let (base, mut notes) = match reshape(image, encoder)? {
        Some(resized) => {
            let note = format!("resized to {}x{}", resized.width(), resized.height());
            (resized, vec![note])
        }
        None => (image.clone(), Vec::new()),
    };
    let first_error = match base.encode_threaded(how, threads) {
        Ok(bytes) => {
            return Ok(Fitted {
                image: base,
                bytes,
                note: notes.join(", "),
            });
        }
        Err(e) => e,
    };
    for (name, make) in VARIANTS {
        let Ok(candidate) = make(&base) else { continue };
        if let Ok(bytes) = candidate.encode_threaded(how, threads) {
            notes.push(name.to_owned());
            return Ok(Fitted {
                image: candidate,
                bytes,
                note: notes.join(", "),
            });
        }
    }
    Err(first_error.into())
}

/// Decodes what `fit_and_encode` wrote; DICOM RLE has no header, so the shape comes from the encoded picture.
pub fn decode(fitted: &Fitted, encoder: Encoder, threads: usize) -> imgalifier::Result<Image> {
    if encoder == Encoder::Rle {
        let i = &fitted.image;
        let shape = FrameShape::new(i.width(), i.height(), i.bits(), i.color());
        return decode_frame(TransferSyntax::RleLossless, &fitted.bytes, shape);
    }
    Decode::new(&fitted.bytes)
        .format(encoder.format())
        .threads(threads)
        .run()
}
