//! Alpha "over" compositing, in place, with an integer path for 8-bit images.

use alloc::borrow::Cow;

use crate::{ColorType, Error, Image, Result, prelude::*};

impl Image {
    /// Alpha "over" compositing of `overlay` with its top left corner at (`x`, `y`) (may be partly or fully outside);
    /// both images need the same bit depth, the result keeps the colour type of `self`.
    pub fn composite_over(&self, overlay: &Self, x: i64, y: i64) -> Result<Self> {
        let mut out = self.clone();
        out.blend_over(overlay, x, y)?;
        Ok(out)
    }

    /// [`Image::composite_over`] in place. An RGBA 8-bit `self` is blended with integer arithmetic and no copy; other
    /// layouts go through RGBA and back.
    pub fn blend_over(&mut self, overlay: &Self, x: i64, y: i64) -> Result<()> {
        if self.bits() != overlay.bits() {
            return Err(Error::InvalidArgument(format!(
                "bit depths {} and {} differ",
                self.bits(),
                overlay.bits()
            )));
        }
        let top = if overlay.color() == ColorType::Rgba {
            Cow::Borrowed(overlay)
        } else {
            Cow::Owned(overlay.to_color(ColorType::Rgba))
        };
        if self.color() == ColorType::Rgba {
            self.blend_rgba(&top, x, y);
            return Ok(());
        }
        let mut base = self.to_color(ColorType::Rgba);
        base.blend_rgba(&top, x, y);
        *self = base.to_color(self.color());
        Ok(())
    }

    fn blend_rgba(&mut self, top: &Self, x: i64, y: i64) {
        let (w, h) = (i64::from(self.width()), i64::from(self.height()));
        let (ow, oh) = (i64::from(top.width()), i64::from(top.height()));
        let (x0, y0, x1, y1) = (
            x.max(0),
            y.max(0),
            x.saturating_add(ow).min(w),
            y.saturating_add(oh).min(h),
        );
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let max = u32::from(self.max_value());
        let rows = (y0..y1).map(|by| {
            let len = (x1 - x0) as usize * 4;
            let base_at = ((by * w + x0) * 4) as usize;
            let top_at = (((by - y) * ow + (x0 - x)) * 4) as usize;
            (base_at, top_at, len)
        });
        if let (Some(base), Some(over)) = (self.as_u8_mut(), top.as_u8()) {
            for (b, o, len) in rows {
                blend_row(&mut base[b..b + len], &over[o..o + len], max);
            }
        } else if let (Some(base), Some(over)) = (self.as_u16_mut(), top.as_u16()) {
            for (b, o, len) in rows {
                blend_row(&mut base[b..b + len], &over[o..o + len], max);
            }
        }
    }
}

trait Sample: Copy + Into<u32> + TryFrom<u32> {}
impl Sample for u8 {}
impl Sample for u16 {}

fn blend_row<T: Sample>(base: &mut [T], over: &[T], max: u32) {
    for (b, o) in base.as_chunks_mut::<4>().0.iter_mut().zip(over.as_chunks::<4>().0) {
        let alpha_top = o[3].into();
        if alpha_top == 0 {
            continue;
        }
        if alpha_top == max {
            b.copy_from_slice(o);
            continue;
        }
        let alpha_base: u32 = b[3].into();
        let weight_base = u64::from(alpha_base) * u64::from(max - alpha_top);
        let weight_top = u64::from(alpha_top) * u64::from(max);
        let total = weight_top + weight_base;
        for k in 0..3 {
            let mixed =
                (u64::from(o[k].into()) * weight_top + u64::from(b[k].into()) * weight_base + total / 2) / total;
            b[k] = narrow(mixed as u32);
        }
        let alpha = alpha_top + (u64::from(alpha_base) * u64::from(max - alpha_top) + u64::from(max) / 2) as u32 / max;
        b[3] = narrow(alpha.min(max));
    }
}

fn narrow<T: Sample>(v: u32) -> T {
    T::try_from(v).unwrap_or_else(|_| unreachable!("blended value is at most the sample maximum"))
}
