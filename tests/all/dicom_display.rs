//! `dicom_rs::display` on in-memory datasets: planar and big endian frames, a palette, window lists and LUT sequences.
#![allow(clippy::unwrap_used)]

use dicom_core::{DataElement, PrimitiveValue, Tag, VR, value::DataSetSequence};
use dicom_dictionary_std::tags::{
    BITS_ALLOCATED, BITS_STORED, BLUE_PALETTE_COLOR_LOOKUP_TABLE_DATA, BLUE_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
    COLUMNS, GREEN_PALETTE_COLOR_LOOKUP_TABLE_DATA, GREEN_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR, HIGH_BIT, LUT_DATA,
    LUT_DESCRIPTOR, MODALITY_LUT_SEQUENCE, PHOTOMETRIC_INTERPRETATION, PIXEL_DATA, PIXEL_REPRESENTATION,
    PLANAR_CONFIGURATION, RED_PALETTE_COLOR_LOOKUP_TABLE_DATA, RED_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR, ROWS,
    SAMPLES_PER_PIXEL, WINDOW_CENTER, WINDOW_WIDTH,
};
use dicom_object::{DefaultDicomObject, FileMetaTableBuilder, InMemDicomObject};
use imagia::dicom_rs::display::{display_frame, display_settings, windows};

const EXPLICIT_VR_LE: &str = "1.2.840.10008.1.2.1";
const EXPLICIT_VR_BE: &str = "1.2.840.10008.1.2.2";
const SOP_CLASS: &str = "1.2.840.10008.5.1.4.1.1.7";

struct Spec<'a> {
    columns: u16,
    rows: u16,
    samples: u16,
    bits: u16,
    photometric: &'a str,
    pixels: Vec<u8>,
}

fn us(tag: Tag, value: u16) -> DataElement<InMemDicomObject> {
    DataElement::new(tag, VR::US, PrimitiveValue::from(value))
}

fn u16s(values: &[u16]) -> PrimitiveValue {
    PrimitiveValue::U16(values.iter().copied().collect())
}

fn dataset(spec: &Spec) -> InMemDicomObject {
    let mut obj = InMemDicomObject::new_empty();
    obj.put(us(ROWS, spec.rows));
    obj.put(us(COLUMNS, spec.columns));
    obj.put(us(SAMPLES_PER_PIXEL, spec.samples));
    obj.put(us(BITS_ALLOCATED, if spec.bits <= 8 { 8 } else { 16 }));
    obj.put(us(BITS_STORED, spec.bits));
    obj.put(us(HIGH_BIT, spec.bits - 1));
    obj.put(us(PIXEL_REPRESENTATION, 0));
    obj.put(DataElement::new(
        PHOTOMETRIC_INTERPRETATION,
        VR::CS,
        PrimitiveValue::from(spec.photometric),
    ));
    obj.put(DataElement::new(
        PIXEL_DATA,
        VR::OB,
        PrimitiveValue::U8(spec.pixels.clone().into()),
    ));
    obj
}

fn file(ts: &str, obj: InMemDicomObject) -> DefaultDicomObject {
    obj.with_meta(
        FileMetaTableBuilder::new()
            .transfer_syntax(ts)
            .media_storage_sop_class_uid(SOP_CLASS)
            .media_storage_sop_instance_uid("1.2.3"),
    )
    .unwrap()
}

fn gray(bits: u16, words: &[u16], ts: &str) -> InMemDicomObject {
    let pixels = words
        .iter()
        .flat_map(|w| {
            if ts == EXPLICIT_VR_BE {
                w.to_be_bytes()
            } else {
                w.to_le_bytes()
            }
        })
        .collect();
    dataset(&Spec {
        columns: words.len() as u16,
        rows: 1,
        samples: 1,
        bits,
        photometric: "MONOCHROME2",
        pixels,
    })
}

#[test]
fn planar_rgb_is_interleaved() {
    let mut obj = dataset(&Spec {
        columns: 2,
        rows: 1,
        samples: 3,
        bits: 8,
        photometric: "RGB",
        pixels: vec![1, 2, 10, 20, 100, 200],
    });
    obj.put(us(PLANAR_CONFIGURATION, 1));
    let image = display_frame(&file(EXPLICIT_VR_LE, obj), 0).unwrap();
    assert_eq!(image.samples_u16(), vec![1, 10, 100, 2, 20, 200]);
}

#[test]
fn big_endian_pixel_data_is_swapped_and_windowed() {
    let mut obj = gray(12, &[0, 2048, 4095], EXPLICIT_VR_BE);
    obj.put(DataElement::new(WINDOW_CENTER, VR::DS, PrimitiveValue::from("2048")));
    obj.put(DataElement::new(WINDOW_WIDTH, VR::DS, PrimitiveValue::from("4096")));
    let image = display_frame(&file(EXPLICIT_VR_BE, obj), 0).unwrap();
    assert_eq!(image.bits(), 8);
    assert_eq!(image.samples_u16(), vec![0, 128, 255]);
}

#[test]
fn every_window_pair_is_listed_and_the_first_is_used() {
    let mut obj = gray(12, &[0, 100, 200], EXPLICIT_VR_LE);
    obj.put(DataElement::new(
        WINDOW_CENTER,
        VR::DS,
        PrimitiveValue::from("100\\2000"),
    ));
    obj.put(DataElement::new(
        WINDOW_WIDTH,
        VR::DS,
        PrimitiveValue::from("200\\4000"),
    ));
    let obj = file(EXPLICIT_VR_LE, obj);
    let list = windows(&obj);
    assert_eq!(list.len(), 2);
    assert_eq!((list[1].center, list[1].width), (2000.0, 4000.0));
    assert_eq!(display_frame(&obj, 0).unwrap().samples_u16(), vec![0, 128, 255]);
}

#[test]
fn modality_lut_sequence_is_read() {
    let mut item = InMemDicomObject::new_empty();
    item.put(DataElement::new(LUT_DESCRIPTOR, VR::US, u16s(&[3, 0, 16])));
    item.put(DataElement::new(LUT_DATA, VR::OW, u16s(&[0, 1000, 2000])));
    let mut obj = gray(12, &[0, 1, 2], EXPLICIT_VR_LE);
    obj.put(DataElement::new(
        MODALITY_LUT_SEQUENCE,
        VR::SQ,
        DataSetSequence::from(vec![item]),
    ));
    let obj = file(EXPLICIT_VR_LE, obj);
    let settings = display_settings(&obj).unwrap();
    assert!(matches!(settings.modality, imagia::dicom::window::Modality::Lut(_)));
    assert_eq!(display_frame(&obj, 0).unwrap().samples_u16(), vec![0, 128, 255]);
}

#[test]
fn an_eight_bit_frame_goes_through_its_window() {
    let mut obj = dataset(&Spec {
        columns: 4,
        rows: 1,
        samples: 1,
        bits: 8,
        photometric: "MONOCHROME2",
        pixels: vec![10, 100, 125, 200],
    });
    let stored = display_frame(&file(EXPLICIT_VR_LE, obj.clone()), 0).unwrap();
    assert_eq!(stored.samples_u16(), vec![10, 100, 125, 200]);
    obj.put(DataElement::new(WINDOW_CENTER, VR::DS, PrimitiveValue::from("125.5")));
    obj.put(DataElement::new(WINDOW_WIDTH, VR::DS, PrimitiveValue::from("51")));
    let shown = display_frame(&file(EXPLICIT_VR_LE, obj), 0).unwrap();
    assert_eq!(shown.samples_u16(), vec![0, 0, 128, 255]);
}

#[test]
fn palette_entries_of_eight_bits_packed_in_words_are_split() {
    let mut obj = dataset(&Spec {
        columns: 4,
        rows: 1,
        samples: 1,
        bits: 8,
        photometric: "PALETTE COLOR",
        pixels: vec![0, 1, 2, 3],
    });
    for (descriptor, data, words) in [
        (
            RED_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            RED_PALETTE_COLOR_LOOKUP_TABLE_DATA,
            [0x140A, 0x001E],
        ),
        (
            GREEN_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            GREEN_PALETTE_COLOR_LOOKUP_TABLE_DATA,
            [0x150B, 0x001F],
        ),
        (
            BLUE_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            BLUE_PALETTE_COLOR_LOOKUP_TABLE_DATA,
            [0x160C, 0x0020],
        ),
    ] {
        obj.put(DataElement::new(descriptor, VR::US, u16s(&[3, 0, 8])));
        obj.put(DataElement::new(data, VR::OW, u16s(&words)));
    }
    let image = display_frame(&file(EXPLICIT_VR_LE, obj), 0).unwrap();
    assert_eq!(image.bits(), 8);
    assert_eq!(
        image.samples_u16(),
        vec![10, 11, 12, 20, 21, 22, 30, 31, 32, 30, 31, 32]
    );
}

#[test]
fn palette_color_expands_to_rgb() {
    let mut obj = dataset(&Spec {
        columns: 3,
        rows: 1,
        samples: 1,
        bits: 8,
        photometric: "PALETTE COLOR",
        pixels: vec![0, 1, 2],
    });
    for (descriptor, data, values) in [
        (
            RED_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            RED_PALETTE_COLOR_LOOKUP_TABLE_DATA,
            [10u16, 20, 30],
        ),
        (
            GREEN_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            GREEN_PALETTE_COLOR_LOOKUP_TABLE_DATA,
            [11, 21, 31],
        ),
        (
            BLUE_PALETTE_COLOR_LOOKUP_TABLE_DESCRIPTOR,
            BLUE_PALETTE_COLOR_LOOKUP_TABLE_DATA,
            [12, 22, 32],
        ),
    ] {
        obj.put(DataElement::new(descriptor, VR::US, u16s(&[3, 0, 8])));
        obj.put(DataElement::new(data, VR::OW, u16s(&values)));
    }
    let image = display_frame(&file(EXPLICIT_VR_LE, obj), 0).unwrap();
    assert_eq!(image.color(), imagia::ColorType::Rgb);
    assert_eq!(image.samples_u16(), vec![10, 11, 12, 20, 21, 22, 30, 31, 32]);
}
