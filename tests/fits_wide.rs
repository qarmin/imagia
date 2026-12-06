//! FITS with 32 and 64-bit integers keeps the 16 most significant bits.
#![cfg(feature = "fits")]
#![allow(clippy::unwrap_used)]

fn card(out: &mut Vec<u8>, text: &str) {
    let mut c = text.as_bytes().to_vec();
    c.resize(80, b' ');
    out.extend_from_slice(&c);
}

fn file(bitpix: u32, bzero: Option<&str>, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for text in [
        format!("{:<8}= {:>20}", "SIMPLE", "T"),
        format!("{:<8}= {:>20}", "BITPIX", bitpix),
        format!("{:<8}= {:>20}", "NAXIS", 2),
        format!("{:<8}= {:>20}", "NAXIS1", 3),
        format!("{:<8}= {:>20}", "NAXIS2", 1),
    ] {
        card(&mut out, &text);
    }
    if let Some(z) = bzero {
        card(&mut out, &format!("{:<8}= {:>20}", "BZERO", z));
    }
    card(&mut out, "END");
    out.resize(2880, b' ');
    out.extend_from_slice(data);
    out.resize(2880 * 2, 0);
    out
}

#[test]
fn thirty_two_bit_signed_and_unsigned() {
    let signed: Vec<u8> = [i32::MIN, 0, i32::MAX].iter().flat_map(|v| v.to_be_bytes()).collect();
    let image = imgalifier::decode(&file(32, None, &signed)).unwrap();
    assert_eq!(image.samples_u16(), [0, 32768, 65535]);
    let unsigned: Vec<u8> = [i32::MIN, 0, i32::MAX].iter().flat_map(|v| v.to_be_bytes()).collect();
    let image = imgalifier::decode(&file(32, Some("2147483648"), &unsigned)).unwrap();
    assert_eq!(image.samples_u16(), [0, 32768, 65535]);
}

#[test]
fn sixty_four_bit_signed() {
    let data: Vec<u8> = [i64::MIN, 0, i64::MAX].iter().flat_map(|v| v.to_be_bytes()).collect();
    let image = imgalifier::decode(&file(64, None, &data)).unwrap();
    assert_eq!(image.samples_u16(), [0, 32768, 65535]);
}
