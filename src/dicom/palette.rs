//! Palette Color (PS3.3 C.7.6.3.1.5): index frames expanded through the three palette lookup tables.

use super::window::Lut;
use crate::{ColorType, Error, Image, Result};

/// Red, Green and Blue Palette Color Lookup Table Descriptor and Data. `Lut::first` is the first stored value mapped,
/// `Lut::bits` the bits per entry (8 or 16).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub red: Lut,
    pub green: Lut,
    pub blue: Lut,
}

impl Palette {
    /// Number of entries as the descriptor stores it: zero means 65536.
    pub const fn entries(descriptor_count: u16) -> usize {
        if descriptor_count == 0 {
            1 << 16
        } else {
            descriptor_count as usize
        }
    }

    /// An RGB image of the palette entries for each index of the gray `image`; indices outside the table take its
    /// first or last entry. Entries of 8 bits give an 8-bit image, anything wider a 16-bit one.
    pub fn apply(&self, image: &Image) -> Result<Image> {
        if image.color() != ColorType::Gray {
            return Err(Error::InvalidArgument("a palette needs a one-sample frame".into()));
        }
        let luts = [&self.red, &self.green, &self.blue];
        if luts.iter().any(|l| l.data.is_empty()) {
            return Err(Error::InvalidArgument("empty palette lookup table".into()));
        }
        let bits = if luts.iter().all(|l| l.bits <= 8) { 8 } else { 16 };
        let entry = |lut: &Lut, index: u16| {
            let at = i32::from(index)
                .saturating_sub(lut.first)
                .clamp(0, lut.data.len() as i32 - 1) as usize;
            let value = lut.data[at];
            if bits == 8 { value & 0xFF } else { value }
        };
        let samples = image
            .samples_u16()
            .iter()
            .flat_map(|&index| luts.map(|lut| entry(lut, index)))
            .collect();
        Image::from_samples(image.width(), image.height(), bits, ColorType::Rgb, samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lut(first: i32, bits: u8, data: &[u16]) -> Lut {
        Lut {
            first,
            bits,
            data: data.to_vec(),
        }
    }

    #[test]
    fn indices_map_through_the_tables_and_clamp() {
        let palette = Palette {
            red: lut(1, 8, &[10, 20]),
            green: lut(1, 8, &[11, 21]),
            blue: lut(1, 8, &[12, 22]),
        };
        let image = Image::from_samples(4, 1, 8, ColorType::Gray, vec![0, 1, 2, 9]).unwrap();
        let out = palette.apply(&image).unwrap();
        assert_eq!(out.bits(), 8);
        assert_eq!(out.samples_u16(), vec![10, 11, 12, 10, 11, 12, 20, 21, 22, 20, 21, 22]);
    }

    #[test]
    fn sixteen_bit_entries_keep_their_range() {
        let table = lut(0, 16, &[0, 65535]);
        let palette = Palette {
            red: table.clone(),
            green: table.clone(),
            blue: table,
        };
        let image = Image::from_samples(2, 1, 8, ColorType::Gray, vec![0, 1]).unwrap();
        let out = palette.apply(&image).unwrap();
        assert_eq!(out.bits(), 16);
        assert_eq!(out.samples_u16(), vec![0, 0, 0, 65535, 65535, 65535]);
    }
}
