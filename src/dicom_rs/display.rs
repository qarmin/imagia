//! A frame of a parsed dataset ready to show: decoded, a palette expanded or a gray frame windowed to 8 bits, with
//! the Modality LUT, VOI LUT and palette read from the dataset. [`display_frame`] does all of it; the parts are public
//! so that a viewer can decode once and change the window with [`window::to_8bit`](crate::dicom::window::to_8bit).

use dicom_core::Tag;
use dicom_dictionary_std::tags::{
    BLUE_PALETTE_COLOR_LOOKUP_TABLE_DATA, BLUE_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
    GREEN_PALETTE_COLOR_LOOKUP_TABLE_DATA, GREEN_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR, LUT_DATA, LUT_DESCRIPTOR,
    MODALITY_LUT_SEQUENCE, PIXEL_REPRESENTATION, PLANAR_CONFIGURATION, RED_PALETTE_COLOR_LOOKUP_TABLE_DATA,
    RED_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR, RESCALE_INTERCEPT, RESCALE_SLOPE, VOILUT_FUNCTION, VOILUT_SEQUENCE,
    WINDOW_CENTER, WINDOW_WIDTH,
};
use dicom_encoding::adapters::PixelDataObject;
use dicom_object::{DefaultDicomObject, InMemDicomObject};

use super::shape;
use crate::{
    ColorType, Error, Image, Result,
    dicom::{
        FrameShape, Photometric, TransferSyntax, decode_frame,
        palette::Palette,
        window::{Display, Lut, Modality, Rescale, Voi, VoiFunction, Window, to_8bit},
    },
};

const SIGNED_PIXEL_REPRESENTATION: i32 = 1;
const PLANAR_BY_PLANE: i32 = 1;
const LUT_DESCRIPTOR_VALUES: usize = 3;

fn integer(obj: &InMemDicomObject, tag: Tag) -> Option<i32> {
    obj.get(tag)?.value().to_int::<i32>().ok()
}

/// A multi-valued DS or numeric element; a decimal string comes back joined with backslashes by `to_str`.
fn numbers(obj: &InMemDicomObject, tag: Tag) -> Vec<f64> {
    let Some(element) = obj.get(tag) else {
        return Vec::new();
    };
    if let Ok(text) = element.value().to_str() {
        return text.split('\\').filter_map(|v| v.trim().parse().ok()).collect();
    }
    element.value().to_multi_float64().unwrap_or_default()
}

fn number(obj: &InMemDicomObject, tag: Tag) -> Option<f64> {
    numbers(obj, tag).first().copied()
}

fn lut(descriptor: Option<Vec<i32>>, data: Option<Vec<u16>>) -> Option<Lut> {
    let descriptor = descriptor.filter(|d| d.len() == LUT_DESCRIPTOR_VALUES)?;
    let bits = u8::try_from(descriptor[2]).ok()?;
    let data = data.filter(|d| !d.is_empty())?;
    let entries = Palette::entries(descriptor[0] as u16);
    // entries of 8 bits are stored two to a word, the first one in the low byte (PS3.3 C.7.6.3.1.6)
    let packed = bits <= 8 && entries > 1 && data.len() == entries.div_ceil(2);
    Some(Lut {
        first: descriptor[1],
        bits,
        data: if packed {
            data.iter()
                .flat_map(|word| word.to_le_bytes().map(u16::from))
                .take(entries)
                .collect()
        } else {
            data
        },
    })
}

fn lut_from(obj: &InMemDicomObject, descriptor: Tag, data: Tag) -> Option<Lut> {
    lut(
        obj.get(descriptor)?.value().to_multi_int::<i32>().ok(),
        obj.get(data)?.value().to_multi_int::<u16>().ok(),
    )
}

fn sequence_lut(obj: &InMemDicomObject, sequence: Tag) -> Option<Lut> {
    let item = obj.get(sequence)?.value().items()?.first()?;
    lut_from(item, LUT_DESCRIPTOR, LUT_DATA)
}

/// Every Window Center and Width pair (0028,1050) and (0028,1051), with the VOI LUT Function (0028,1056).
/// Pairs with a width below 1 are left out.
pub fn windows(obj: &DefaultDicomObject) -> Vec<Window> {
    let function = obj
        .get(VOILUT_FUNCTION)
        .and_then(|e| e.value().to_str().ok())
        .and_then(|f| VoiFunction::from_dicom(f.trim()))
        .unwrap_or_default();
    numbers(obj, WINDOW_CENTER)
        .into_iter()
        .zip(numbers(obj, WINDOW_WIDTH))
        .filter(|&(_, width)| width >= 1.0)
        .map(|(center, width)| Window {
            center,
            width,
            function,
        })
        .collect()
}

/// The palette of a PALETTE COLOR dataset, `None` when a table is missing.
pub fn palette(obj: &DefaultDicomObject) -> Option<Palette> {
    Some(Palette {
        red: lut_from(
            obj,
            RED_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            RED_PALETTE_COLOR_LOOKUP_TABLE_DATA,
        )?,
        green: lut_from(
            obj,
            GREEN_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            GREEN_PALETTE_COLOR_LOOKUP_TABLE_DATA,
        )?,
        blue: lut_from(
            obj,
            BLUE_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            BLUE_PALETTE_COLOR_LOOKUP_TABLE_DATA,
        )?,
    })
}

/// Pixel Representation, the Modality LUT (a sequence, else Rescale Slope and Intercept) and the VOI LUT (the first
/// window, else the first VOI LUT sequence item, else the frame's own range) of the dataset.
pub fn display_settings(obj: &DefaultDicomObject) -> Result<Display> {
    let modality = sequence_lut(obj, MODALITY_LUT_SEQUENCE).map_or_else(
        || {
            Modality::Rescale(Rescale {
                slope: number(obj, RESCALE_SLOPE).unwrap_or(1.0),
                intercept: number(obj, RESCALE_INTERCEPT).unwrap_or(0.0),
            })
        },
        Modality::Lut,
    );
    let voi = match windows(obj).first() {
        Some(&window) => Voi::Window(window),
        None => sequence_lut(obj, VOILUT_SEQUENCE).map_or(Voi::Auto, Voi::Lut),
    };
    Ok(Display {
        signed: integer(obj, PIXEL_REPRESENTATION) == Some(SIGNED_PIXEL_REPRESENTATION),
        modality,
        voi,
        photometric: frame_shape(obj)?.photometric,
    })
}

fn frame_shape(obj: &DefaultDicomObject) -> Result<FrameShape> {
    let mut frame = shape(obj).map_err(|name| Error::corrupt("dicom", format!("missing or unsupported {name}")))?;
    frame.planar = integer(obj, PLANAR_CONFIGURATION) == Some(PLANAR_BY_PLANE);
    Ok(frame)
}

/// Frame `index` as the codecs return it: stored values, unsigned, Planar Configuration 1 interleaved, no
/// windowing and no palette.
pub fn decode_object_frame(obj: &DefaultDicomObject, index: u32) -> Result<Image> {
    let uid = obj.transfer_syntax_uid();
    let ts = TransferSyntax::from_uid(uid).ok_or_else(|| Error::unsupported("dicom", uid))?;
    let data = obj
        .frame_pixel_data(index)
        .ok_or_else(|| Error::InvalidArgument(format!("no frame {index}")))?;
    crate::error::guard("dicom", || decode_frame(ts, &data, frame_shape(obj)?))
}

/// Frame `index` for display with the dataset's own settings ([`display_settings`]).
pub fn display_frame(obj: &DefaultDicomObject, index: u32) -> Result<Image> {
    display_frame_with(obj, index, &display_settings(obj)?)
}

/// Frame `index` for display with `display` instead of the dataset's window: a PALETTE COLOR frame is expanded through
/// the dataset's palette, a gray frame windowed to 8 bits (one of up to 8 unsigned bits without a window and MONOCHROME1 stays as stored), colour returned as is.
pub fn display_frame_with(obj: &DefaultDicomObject, index: u32, display: &Display) -> Result<Image> {
    let image = decode_object_frame(obj, index)?;
    if image.color() != ColorType::Gray {
        return Ok(image);
    }
    if display.photometric == Photometric::PaletteColor {
        let palette = palette(obj).ok_or_else(|| Error::corrupt("dicom", "PALETTE COLOR without its lookup tables"))?;
        return palette.apply(&image);
    }
    let shown_as_stored = image.bits() <= 8
        && !display.signed
        && display.voi == Voi::Auto
        && display.photometric != Photometric::Monochrome1;
    if shown_as_stored {
        Ok(image)
    } else {
        to_8bit(&image, display)
    }
}
