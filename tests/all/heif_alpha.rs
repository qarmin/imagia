//! Alpha of overlays, identity items and planes with transforms of their own, with a fake codec of plain gray samples.

use imagia::codecs::heif::{ChromaFormat, CodecBackend, Decoder, Error, FourCc, Limits, Result, YuvImage};

use crate::heif_common::{ItemSpec, build, bx, full};

struct GrayCodec;

impl CodecBackend for GrayCodec {
    fn handles(&self, item_type: FourCc) -> bool {
        &item_type == b"fake"
    }

    /// Payload: width, height, then the samples.
    fn decode(&self, _config: &[u8], payload: &[u8]) -> Result<YuvImage> {
        let [w, h, samples @ ..] = payload else {
            return Err(Error::Invalid("fake payload"));
        };
        let mut picture = YuvImage::new(u32::from(*w), u32::from(*h), 8, ChromaFormat::Monochrome)?;
        picture.planes[0] = samples.iter().copied().map(u16::from).collect();
        Ok(picture)
    }
}

const CODEC: u8 = 1;
const ALPHA: u8 = 2;
const CCW: u8 = 3;
const CW: u8 = 4;
const FLIP: u8 = 5;
const OPAQUE: u16 = 0xFFFF;

#[expect(clippy::trivially_copy_pass_by_ref, reason = "`ItemSpec` keeps the reference")]
fn item(id: u16, kind: &'static [u8; 4], payload: &[u8], props: &[u8]) -> ItemSpec {
    ItemSpec {
        id,
        kind,
        payload: payload.to_vec(),
        props: props.to_vec(),
    }
}

/// A 3x1 overlay of gray 16 with the given opacity and one layer at (1, 0).
fn overlay(id: u16, opacity: u16) -> ItemSpec {
    let mut payload = vec![0, 0, 16, 16, 16, 16, 16, 16];
    payload.extend(opacity.to_be_bytes());
    payload.extend([0, 3, 0, 1, 0, 1, 0, 0]);
    item(id, b"iovl", &payload, &[6])
}

type Refs<'a> = &'a [(&'a [u8; 4], u16, Vec<u16>)];

/// Whether `info` promises alpha, and (gray, alpha) of every pixel; 8 and 16 bits have to agree.
fn decode(items: &[ItemSpec], refs: Refs) -> Result<(bool, Vec<(u8, u8)>)> {
    let ispe = |w: u32, h: u32| full(*b"ispe", 0, &[w.to_be_bytes(), h.to_be_bytes()].concat());
    let props = [
        bx(*b"hvcC", &[1]),
        full(*b"auxC", 0, b"urn:mpeg:hevc:2015:auxid:1\0"),
        bx(*b"irot", &[1]),
        bx(*b"irot", &[3]),
        bx(*b"imir", &[0]),
        ispe(3, 1),
        ispe(2, 1),
        ispe(1, 2),
    ];
    let file = build(items, &props, refs, 1);
    let decoder = Decoder::new(&file, GrayCodec, Limits::default())?;
    let narrow = decoder.decode_primary()?.data;
    let wide = decoder.decode_primary_16()?.data;
    assert!(narrow.iter().zip(&wide).all(|(&n, &w)| u16::from(n) * 257 == w));
    let pixels = narrow.as_chunks::<4>().0.iter().map(|p| (p[0], p[3])).collect();
    Ok((decoder.info()?.has_alpha, pixels))
}

const WIDE: u8 = 7;
const TALL: u8 = 8;

#[test]
fn a_transparent_overlay_canvas_is_reported_and_kept() {
    let layer = item(2, b"fake", &[1, 1, 200], &[CODEC]);
    let over = |opacity| {
        decode(
            &[overlay(1, opacity), item(2, b"fake", &layer.payload, &layer.props)],
            &[(b"dimg", 1, vec![2])],
        )
        .unwrap()
    };
    assert_eq!(over(OPAQUE), (false, vec![(16, 255), (200, 255), (16, 255)]));
    assert_eq!(over(0), (true, vec![(16, 0), (200, 255), (16, 0)]));
    assert_eq!(over(0x8080), (true, vec![(16, 128), (200, 255), (16, 128)]));
}

#[test]
fn an_overlay_takes_its_own_alpha_plane() {
    let items = [
        overlay(1, OPAQUE),
        item(2, b"fake", &[1, 1, 200], &[CODEC]),
        item(3, b"fake", &[3, 1, 0, 90, 255], &[CODEC, ALPHA]),
    ];
    let refs: Refs = &[(b"dimg", 1, vec![2]), (b"auxl", 3, vec![1])];
    assert_eq!(
        decode(&items, refs).unwrap(),
        (true, vec![(16, 0), (200, 90), (16, 255)])
    );
}

/// The source [10, 20] turned counter-clockwise is 20 above 10; the plane of the `iden` item covers that picture.
#[test]
fn the_alpha_of_an_identity_item_covers_the_turned_source() {
    let refs: Refs = &[(b"dimg", 1, vec![2]), (b"auxl", 3, vec![1])];
    let derived = |own: &[u8], plane: &[u8]| {
        let items = [
            item(1, b"iden", &[], own),
            item(2, b"fake", &[2, 1, 10, 20], &[CODEC, WIDE, CCW]),
            item(3, b"fake", &[1, 2, 100, 200], &[&[CODEC, ALPHA, TALL], plane].concat()),
        ];
        decode(&items, refs).unwrap()
    };
    assert_eq!(derived(&[TALL], &[]), (true, vec![(20, 100), (10, 200)]));
    let flipped = (true, vec![(10, 200), (20, 100)]);
    assert_eq!(derived(&[TALL, FLIP], &[FLIP]), flipped);
    assert_eq!(derived(&[TALL, FLIP], &[]), flipped);
}

#[test]
fn an_alpha_plane_is_turned_by_its_own_properties() {
    let items = [
        item(1, b"fake", &[2, 1, 10, 20], &[CODEC, WIDE]),
        item(2, b"fake", &[1, 2, 100, 200], &[CODEC, ALPHA, TALL, CW]),
    ];
    let expected = (true, vec![(10, 200), (20, 100)]);
    assert_eq!(decode(&items, &[(b"auxl", 2, vec![1])]).unwrap(), expected);

    let through_identity = [
        item(1, b"fake", &[2, 1, 10, 20], &[CODEC, WIDE]),
        item(2, b"iden", &[], &[ALPHA, WIDE]),
        item(3, b"fake", &[1, 2, 100, 200], &[CODEC, TALL, CW]),
    ];
    let refs: Refs = &[(b"auxl", 2, vec![1]), (b"dimg", 2, vec![3])];
    assert_eq!(decode(&through_identity, refs).unwrap(), expected);
}

#[test]
fn an_identity_item_shows_an_overlay_but_overlays_do_not_nest() {
    let layer = || item(4, b"fake", &[1, 1, 200], &[CODEC]);
    let items = [item(1, b"iden", &[], &[6]), overlay(2, 0), layer()];
    let refs: Refs = &[(b"dimg", 1, vec![2]), (b"dimg", 2, vec![4])];
    assert_eq!(
        decode(&items, refs).unwrap(),
        (true, vec![(16, 0), (200, 255), (16, 0)])
    );

    let nested = [overlay(1, 0), item(2, b"iden", &[], &[6]), overlay(3, 0), layer()];
    let refs: Refs = &[(b"dimg", 1, vec![2]), (b"dimg", 2, vec![3]), (b"dimg", 3, vec![4])];
    assert!(matches!(
        decode(&nested, refs),
        Err(Error::Invalid("nested derived images"))
    ));
}
