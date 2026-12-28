//! Pixar `LogL` / `LogLuv` (photometric 32844 / 32845) with `SGILog` run-length coding (compression 34676), decoded to
//! linear values as libtiff's `SGILOGDATAFMT_FLOAT` does; `LogLuv` is converted from CIE XYZ to RGB with libtiff's matrix.
//! 24-bit `LogLuv` (compression 34677) stores three bytes per pixel without run-length coding.

use super::{CODEC, Ifd, corrupt};
use crate::{ColorType, Error, FloatImage, Result, prelude::*};

const UV_SCALE: f64 = 410.0;
const XYZ_TO_RGB: [[f64; 3]; 3] = [[2.690, -1.276, -0.414], [-1.022, 1.978, 0.044], [0.061, -0.224, 1.163]];

const UV_SQUARE: f64 = 0.0035;
const UV_V_START: f64 = 0.016940;
const UV_NEUTRAL: (f64, f64) = (0.210526316, 0.473684211);

/// Per `v` row of the 14-bit chroma index: the `u` of the row's left edge and the number of `u` squares, recovered
/// from libtiff's decoding of all 16384 codes (`docs/DECISIONS.md`).
const UV_ROWS: [(f32, u16); 163] = [
    (0.247663, 4),
    (0.243779, 6),
    (0.241684, 7),
    (0.237874, 9),
    (0.235906, 10),
    (0.232153, 12),
    (0.228352, 14),
    (0.226259, 15),
    (0.222371, 17),
    (0.220410, 18),
    (0.214710, 21),
    (0.212714, 22),
    (0.210721, 23),
    (0.204976, 26),
    (0.202986, 27),
    (0.199245, 29),
    (0.195525, 31),
    (0.193560, 32),
    (0.189878, 34),
    (0.186216, 36),
    (0.186216, 36),
    (0.182592, 38),
    (0.179003, 40),
    (0.175466, 42),
    (0.172001, 44),
    (0.172001, 44),
    (0.168612, 46),
    (0.168612, 46),
    (0.163575, 49),
    (0.158642, 52),
    (0.158642, 52),
    (0.158642, 52),
    (0.153815, 55),
    (0.153815, 55),
    (0.149097, 58),
    (0.149097, 58),
    (0.142746, 62),
    (0.142746, 62),
    (0.142746, 62),
    (0.138270, 65),
    (0.138270, 65),
    (0.138270, 65),
    (0.132166, 69),
    (0.132166, 69),
    (0.126204, 73),
    (0.126204, 73),
    (0.126204, 73),
    (0.120381, 77),
    (0.120381, 77),
    (0.120381, 77),
    (0.120381, 77),
    (0.112962, 82),
    (0.112962, 82),
    (0.112962, 82),
    (0.107450, 86),
    (0.107450, 86),
    (0.107450, 86),
    (0.107450, 86),
    (0.100343, 91),
    (0.100343, 91),
    (0.100343, 91),
    (0.095126, 95),
    (0.095126, 95),
    (0.095126, 95),
    (0.095126, 95),
    (0.088276, 100),
    (0.088276, 100),
    (0.088276, 100),
    (0.088276, 100),
    (0.081523, 105),
    (0.081523, 105),
    (0.081523, 105),
    (0.081523, 105),
    (0.074861, 110),
    (0.074861, 110),
    (0.074861, 110),
    (0.074861, 110),
    (0.068290, 115),
    (0.068290, 115),
    (0.068290, 115),
    (0.068290, 115),
    (0.063573, 119),
    (0.063573, 119),
    (0.063573, 119),
    (0.063573, 119),
    (0.057219, 124),
    (0.057219, 124),
    (0.057219, 124),
    (0.057219, 124),
    (0.050985, 129),
    (0.050985, 129),
    (0.050985, 129),
    (0.050985, 129),
    (0.050985, 129),
    (0.044859, 134),
    (0.044859, 134),
    (0.044859, 134),
    (0.044859, 134),
    (0.040571, 138),
    (0.040571, 138),
    (0.040571, 138),
    (0.040571, 138),
    (0.036339, 142),
    (0.036339, 142),
    (0.036339, 142),
    (0.036339, 142),
    (0.032139, 146),
    (0.032139, 146),
    (0.032139, 146),
    (0.032139, 146),
    (0.027947, 150),
    (0.027947, 150),
    (0.027947, 150),
    (0.023739, 154),
    (0.023739, 154),
    (0.023739, 154),
    (0.023739, 154),
    (0.019504, 158),
    (0.019504, 158),
    (0.019504, 158),
    (0.016976, 161),
    (0.016976, 161),
    (0.016976, 161),
    (0.016976, 161),
    (0.012639, 165),
    (0.012639, 165),
    (0.012639, 165),
    (0.009991, 168),
    (0.009991, 168),
    (0.009991, 168),
    (0.009016, 170),
    (0.009016, 170),
    (0.009016, 170),
    (0.006217, 173),
    (0.006217, 173),
    (0.005097, 175),
    (0.005097, 175),
    (0.005097, 175),
    (0.003909, 177),
    (0.003909, 177),
    (0.002340, 177),
    (0.002389, 170),
    (0.001068, 164),
    (0.001653, 157),
    (0.000717, 150),
    (0.001614, 143),
    (0.000270, 136),
    (0.000484, 129),
    (0.001103, 123),
    (0.001242, 115),
    (0.001188, 109),
    (0.001011, 103),
    (0.000709, 97),
    (0.000301, 89),
    (0.002416, 82),
    (0.003251, 76),
    (0.003246, 69),
    (0.004141, 62),
    (0.005963, 55),
    (0.008839, 47),
    (0.010490, 40),
    (0.016994, 31),
    (0.023659, 21),
];

#[derive(Clone, Copy)]
enum Layout {
    LogL,
    LogLuv24,
    LogLuv32,
}

impl Layout {
    fn bytes(self) -> usize {
        match self {
            Self::LogL => 2,
            Self::LogLuv24 => 3,
            Self::LogLuv32 => 4,
        }
    }
}

/// One row of byte planes, most significant first, each run-length coded: a byte >= 128 repeats the next byte
/// `byte - 126` times, a smaller byte copies that many literal bytes.
fn decode_row(data: &[u8], pos: &mut usize, codes: &mut [u32], layout: Layout) -> Result<()> {
    codes.fill(0);
    for plane in (0..layout.bytes()).rev() {
        let shift = plane * 8;
        let mut i = 0;
        while i < codes.len() {
            let &rc = data
                .get(*pos)
                .ok_or_else(|| corrupt("short SGILog row").with_kind(crate::ErrorKind::Truncated))?;
            *pos += 1;
            if rc >= 128 {
                let &b = data
                    .get(*pos)
                    .ok_or_else(|| corrupt("short SGILog run").with_kind(crate::ErrorKind::Truncated))?;
                *pos += 1;
                for code in codes.iter_mut().skip(i).take(usize::from(rc) - 126) {
                    *code |= u32::from(b) << shift;
                    i += 1;
                }
            } else {
                let n = usize::from(rc).min(codes.len() - i);
                let literal = data
                    .get(*pos..*pos + n)
                    .ok_or_else(|| corrupt("short SGILog literal").with_kind(crate::ErrorKind::Truncated))?;
                *pos += n;
                for (code, &b) in codes[i..i + n].iter_mut().zip(literal) {
                    *code |= u32::from(b) << shift;
                }
                i += n;
            }
        }
    }
    Ok(())
}

fn unpack_row24(data: &[u8], pos: &mut usize, codes: &mut [u32]) -> Result<()> {
    let row = data
        .get(*pos..*pos + 3 * codes.len())
        .ok_or_else(|| corrupt("short SGILog24 row").with_kind(crate::ErrorKind::Truncated))?;
    *pos += row.len();
    for (code, b) in codes.iter_mut().zip(row.as_chunks::<3>().0) {
        *code = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
    }
    Ok(())
}

fn log_l16_to_y(p: u32) -> f64 {
    let le = p & 0x7fff;
    if le == 0 {
        return 0.0;
    }
    let y = (core::f64::consts::LN_2 / 256.0 * (f64::from(le) + 0.5) - core::f64::consts::LN_2 * 64.0).exp();
    if p & 0x8000 != 0 { -y } else { y }
}

fn log_l10_to_y(p: u32) -> f64 {
    if p == 0 {
        return 0.0;
    }
    (core::f64::consts::LN_2 / 64.0 * (f64::from(p) + 0.5) - core::f64::consts::LN_2 * 12.0).exp()
}

fn uv_rows_cumulative() -> &'static [u16; 163] {
    static CUMULATIVE: crate::sync::OnceLock<[u16; 163]> = crate::sync::OnceLock::new();
    CUMULATIVE.get_or_init(|| {
        let mut sum = 0;
        UV_ROWS.map(|(_, count)| {
            let start = sum;
            sum += count;
            start
        })
    })
}

fn uv_decode(code: u32) -> (f64, f64) {
    let starts = uv_rows_cumulative();
    let row = starts.partition_point(|&start| u32::from(start) <= code) - 1;
    let (u_start, count) = UV_ROWS[row];
    let column = code - u32::from(starts[row]);
    if column >= u32::from(count) {
        return UV_NEUTRAL;
    }
    (
        f64::from(u_start) + (f64::from(column) + 0.5) * UV_SQUARE,
        UV_V_START + (row as f64 + 0.5) * UV_SQUARE,
    )
}

fn log_luv24_to_xyz(p: u32) -> [f64; 3] {
    uv_to_xyz(log_l10_to_y((p >> 14) & 0x3ff), uv_decode(p & 0x3fff))
}

fn log_luv32_to_xyz(p: u32) -> [f64; 3] {
    let u = (f64::from((p >> 8) & 0xff) + 0.5) / UV_SCALE;
    let v = (f64::from(p & 0xff) + 0.5) / UV_SCALE;
    uv_to_xyz(log_l16_to_y(p >> 16), (u, v))
}

fn uv_to_xyz(l: f64, (u, v): (f64, f64)) -> [f64; 3] {
    if l <= 0.0 {
        return [0.0; 3];
    }
    let s = 1.0 / (6.0 * u - 16.0 * v + 12.0);
    let (x, y) = (9.0 * u * s, 4.0 * v * s);
    [x / y * l, l, (1.0 - x - y) / y * l]
}

pub(super) fn decode(ifd: &Ifd, bytes: &[u8], (width, height): (usize, usize), photometric: u64) -> Result<FloatImage> {
    let layout = match (ifd.int_or(259, 1), photometric, ifd.int_or(277, 1)) {
        (34676, 32844, 1) => Layout::LogL,
        (34676, 32845, 3) => Layout::LogLuv32,
        (34677, 32845, 3) => Layout::LogLuv24,
        _ => return Err(Error::unsupported(CODEC, "this SGILog layout")),
    };
    if ifd.int_or(284, 1) == 2 {
        return Err(Error::unsupported(CODEC, "planar SGILog"));
    }
    let tiled = ifd.has(322);
    let (block_width, block_height, offset_tag, count_tag) = if tiled {
        let side = |tag| (ifd.int_or(tag, 0) as usize).clamp(1, 1 << 16);
        (side(322), side(323), 324, 325)
    } else {
        let rows_per_strip = (ifd.int_or(278, height as u64).min(height as u64) as usize).max(1);
        (width, rows_per_strip, 273, 279)
    };
    if block_width as u64 * block_height as u64 > (width as u64 * height as u64).max(1 << 20) * 4 {
        return Err(corrupt("SGILog tiles far larger than the image"));
    }
    let offsets = ifd.ints(offset_tag).ok_or_else(|| corrupt("no block offsets"))?;
    let counts = ifd.ints(count_tag).ok_or_else(|| corrupt("no block byte counts"))?;
    let across = width.div_ceil(block_width);
    let mut codes = vec![0u32; width * height];
    let mut block = vec![0u32; block_width * block_height];
    for (index, (&offset, &count)) in offsets.iter().zip(&counts).enumerate() {
        let (x0, y0) = ((index % across) * block_width, (index / across) * block_height);
        if y0 >= height {
            break;
        }
        let start = usize::try_from(offset).map_err(|_| corrupt("bad block offset"))?;
        let end = start
            .saturating_add(usize::try_from(count).unwrap_or(usize::MAX))
            .min(bytes.len());
        let data = bytes
            .get(start..end)
            .ok_or_else(|| corrupt("block outside the file").with_kind(crate::ErrorKind::Truncated))?;
        let rows = if tiled {
            block_height
        } else {
            block_height.min(height - y0)
        };
        let mut pos = 0;
        for row in block.chunks_mut(block_width).take(rows) {
            match layout {
                Layout::LogLuv24 => unpack_row24(data, &mut pos, row)?,
                Layout::LogL | Layout::LogLuv32 => decode_row(data, &mut pos, row, layout)?,
            }
        }
        let visible = block_width.min(width - x0);
        for (y, row) in block.chunks(block_width).take(rows.min(height - y0)).enumerate() {
            let at = (y0 + y) * width + x0;
            codes[at..at + visible].copy_from_slice(&row[..visible]);
        }
    }
    match layout {
        Layout::LogL => {
            let data = codes.iter().map(|&p| log_l16_to_y(p) as f32).collect();
            FloatImage::new(width as u32, height as u32, ColorType::Gray, data)
        }
        Layout::LogLuv24 | Layout::LogLuv32 => {
            let to_xyz = match layout {
                Layout::LogLuv24 => log_luv24_to_xyz,
                Layout::LogL | Layout::LogLuv32 => log_luv32_to_xyz,
            };
            let data = codes
                .iter()
                .flat_map(|&p| {
                    let xyz = to_xyz(p);
                    XYZ_TO_RGB.map(|m| (m[0] * xyz[0] + m[1] * xyz[1] + m[2] * xyz[2]) as f32)
                })
                .collect();
            FloatImage::new(width as u32, height as u32, ColorType::Rgb, data)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_byte_planes_of_runs_and_literals() {
        let data = [129, 0x3c, 128, 0x11, 1, 0x22];
        let mut codes = [0; 3];
        let mut pos = 0;
        decode_row(&data, &mut pos, &mut codes, Layout::LogL).unwrap();
        assert_eq!(codes, [0x3c11, 0x3c11, 0x3c22]);
        assert_eq!(pos, 6);
        let mut pos = 0;
        decode_row(&data[..3], &mut pos, &mut codes, Layout::LogL).unwrap_err();
    }

    #[test]
    fn log_values_follow_libtiff() {
        assert!((log_l16_to_y(15386) - 2f64.powf(15386.5 / 256.0 - 64.0)).abs() < 1e-12);
        assert_eq!(log_l16_to_y(0x8000), 0.0);
        assert!(log_l16_to_y(0x8000 | 0x3C1A) < 0.0);
        let [x, y, z] = log_luv32_to_xyz(15386 << 16 | 0x5a << 8 | 0xbe);
        assert!(y > 0.06 && x > 0.0 && z > 0.0);
    }

    #[test]
    fn uv_index_covers_16289_squares() {
        assert_eq!(UV_ROWS.iter().map(|r| u32::from(r.1)).sum::<u32>(), 16289);
        let (u, v) = uv_decode(5);
        assert!((u - (0.243779 + 1.5 * UV_SQUARE)).abs() < 1e-7 && (v - (UV_V_START + 1.5 * UV_SQUARE)).abs() < 1e-12);
        assert_eq!(uv_decode(16288).1, UV_V_START + 162.5 * UV_SQUARE);
        assert_eq!(uv_decode(16289), UV_NEUTRAL);
        assert_eq!(uv_decode(0x3fff), UV_NEUTRAL);
    }
}
