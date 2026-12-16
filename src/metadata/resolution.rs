//! Physical pixel density as the containers store it.

use super::Reader;

/// Unit of [`Resolution`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionUnit {
    /// No absolute unit, the values give only the pixel aspect ratio.
    Aspect,
    Inch,
    Centimeter,
    Meter,
}

/// Pixels per [`ResolutionUnit`] along each axis, as the rational numerator and denominator the file stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolution {
    pub x: (u32, u32),
    pub y: (u32, u32),
    pub unit: ResolutionUnit,
}

const CM_PER_INCH: f64 = 2.54;
const CM_PER_METER: f64 = 100.0;

impl Resolution {
    /// Pixels per inch along x and y; `None` for [`ResolutionUnit::Aspect`] or a zero value.
    pub fn dpi(&self) -> Option<(f64, f64)> {
        let per_inch = match self.unit {
            ResolutionUnit::Aspect => return None,
            ResolutionUnit::Inch => 1.0,
            ResolutionUnit::Centimeter => CM_PER_INCH,
            ResolutionUnit::Meter => CM_PER_INCH / CM_PER_METER,
        };
        let value = |(n, d): (u32, u32)| (n != 0 && d != 0).then(|| f64::from(n) / f64::from(d) * per_inch);
        Some((value(self.x)?, value(self.y)?))
    }

    /// Size in inches of an image of `width` x `height` pixels, for page layout; `None` without a physical unit.
    pub fn size_in_inches(&self, width: u32, height: u32) -> Option<(f64, f64)> {
        let (x, y) = self.dpi()?;
        Some((f64::from(width) / x, f64::from(height) / y))
    }
}

const TAG_X_RESOLUTION: u16 = 282;
const TAG_Y_RESOLUTION: u16 = 283;
const TAG_RESOLUTION_UNIT: u16 = 296;
const TIFF_SHORT: u16 = 3;
const TIFF_RATIONAL: u16 = 5;

pub(super) fn from_ifd0(r: &Reader) -> Option<Resolution> {
    let entries = super::ifd0_entries(r);
    let rational = |tag| {
        let e = entries
            .iter()
            .find(|e| e.0 == tag && e.1 == TIFF_RATIONAL && e.2 >= 1)?;
        let at = r.u32(e.3)? as usize;
        Some((r.u32(at)?, r.u32(at.checked_add(4)?)?))
    };
    let unit = match entries
        .iter()
        .find(|e| e.0 == TAG_RESOLUTION_UNIT && e.1 == TIFF_SHORT && e.2 == 1)
        .and_then(|e| r.u16(e.3))
    {
        Some(1) => ResolutionUnit::Aspect,
        None | Some(2) => ResolutionUnit::Inch,
        Some(3) => ResolutionUnit::Centimeter,
        Some(_) => return None,
    };
    Some(Resolution {
        x: rational(TAG_X_RESOLUTION)?,
        y: rational(TAG_Y_RESOLUTION)?,
        unit,
    })
}

/// The JFIF APP0 payload after its identifier: version, unit, x and y density.
pub(super) fn from_jfif(payload: &[u8]) -> Option<Resolution> {
    let &[_, _, unit, xh, xl, yh, yl, ..] = payload else {
        return None;
    };
    let unit = match unit {
        0 => ResolutionUnit::Aspect,
        1 => ResolutionUnit::Inch,
        2 => ResolutionUnit::Centimeter,
        _ => return None,
    };
    density(
        u32::from(u16::from_be_bytes([xh, xl])),
        u32::from(u16::from_be_bytes([yh, yl])),
        unit,
    )
}

/// The body of a PNG `pHYs` chunk.
pub(super) fn from_phys(body: &[u8]) -> Option<Resolution> {
    let &[x0, x1, x2, x3, y0, y1, y2, y3, unit] = body else {
        return None;
    };
    let unit = match unit {
        0 => ResolutionUnit::Aspect,
        1 => ResolutionUnit::Meter,
        _ => return None,
    };
    density(
        u32::from_be_bytes([x0, x1, x2, x3]),
        u32::from_be_bytes([y0, y1, y2, y3]),
        unit,
    )
}

/// The signed little-endian pixels per metre of a BITMAPINFOHEADER; only positive values count.
pub(super) fn from_bmp(fields: &[u8]) -> Option<Resolution> {
    let &[x0, x1, x2, x3, y0, y1, y2, y3] = fields else {
        return None;
    };
    let positive = |v: i32| u32::try_from(v).ok();
    density(
        positive(i32::from_le_bytes([x0, x1, x2, x3]))?,
        positive(i32::from_le_bytes([y0, y1, y2, y3]))?,
        ResolutionUnit::Meter,
    )
}

fn density(x: u32, y: u32, unit: ResolutionUnit) -> Option<Resolution> {
    (x != 0 && y != 0).then_some(Resolution {
        x: (x, 1),
        y: (y, 1),
        unit,
    })
}
