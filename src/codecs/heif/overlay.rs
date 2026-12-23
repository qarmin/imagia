use crate::codecs::heif::{
    container::OverlayInfo,
    image::{RgbaImage, RgbaImage16},
};

/// The empty picture of an overlay, filled with its colour.
pub fn canvas(info: &OverlayInfo) -> RgbaImage {
    let fill = info.canvas_fill.map(|v| (v >> 8) as u8);
    let len = info.width as usize * info.height as usize * 4;
    RgbaImage {
        width: info.width,
        height: info.height,
        data: fill.iter().copied().cycle().take(len).collect(),
    }
}

/// [`canvas`] at 16 bits per sample.
pub fn canvas16(info: &OverlayInfo) -> RgbaImage16 {
    let len = info.width as usize * info.height as usize * 4;
    RgbaImage16 {
        width: info.width,
        height: info.height,
        data: info.canvas_fill.iter().copied().cycle().take(len).collect(),
    }
}

/// Paints `layer` over the canvas at `offset`, using straight-alpha "over".
pub fn paint(canvas: &mut RgbaImage, layer: &RgbaImage, offset: (i32, i32)) {
    paint_samples(
        (&mut canvas.data, canvas.width, canvas.height),
        (&layer.data, layer.width, layer.height),
        offset,
        blend,
    );
}

/// [`paint`] at 16 bits per sample.
pub fn paint16(canvas: &mut RgbaImage16, layer: &RgbaImage16, offset: (i32, i32)) {
    paint_samples(
        (&mut canvas.data, canvas.width, canvas.height),
        (&layer.data, layer.width, layer.height),
        offset,
        blend16,
    );
}

fn paint_samples<T>(
    (data, width, height): (&mut [T], u32, u32),
    (layer, layer_width, layer_height): (&[T], u32, u32),
    (ox, oy): (i32, i32),
    blend: impl Fn(&[T], &mut [T]),
) {
    let (cw, ch, lw) = (width as usize, height as usize, layer_width as usize);
    for ly in 0..layer_height as usize {
        let Some(y) = usize::try_from(i64::from(oy) + ly as i64).ok().filter(|&y| y < ch) else {
            continue;
        };
        for lx in 0..lw {
            let Some(x) = usize::try_from(i64::from(ox) + lx as i64).ok().filter(|&x| x < cw) else {
                continue;
            };
            let src = layer.get((ly * lw + lx) * 4..).and_then(|s| s.get(..4));
            let dst = data.get_mut((y * cw + x) * 4..).and_then(|d| d.get_mut(..4));
            if let (Some(s), Some(d)) = (src, dst) {
                blend(s, d);
            }
        }
    }
}

fn blend16(src: &[u16], dst: &mut [u16]) {
    let (Some(&[sr, sg, sb, sa]), Some([dr, dg, db, da])) = (src.first_chunk::<4>(), dst.first_chunk_mut::<4>()) else {
        return;
    };
    if sa == 65535 {
        (*dr, *dg, *db, *da) = (sr, sg, sb, sa);
        return;
    }
    let (sa, a) = (u64::from(sa), u64::from(*da));
    let out_a = sa * 65535 + a * (65535 - sa);
    if out_a == 0 {
        (*dr, *dg, *db, *da) = (0, 0, 0, 0);
        return;
    }
    let mix =
        |s: u16, d: u16| ((u64::from(s) * sa * 65535 + u64::from(d) * a * (65535 - sa) + out_a / 2) / out_a) as u16;
    (*dr, *dg, *db) = (mix(sr, *dr), mix(sg, *dg), mix(sb, *db));
    *da = out_a.div_ceil(65535).min(65535) as u16;
}

fn blend(src: &[u8], dst: &mut [u8]) {
    let (Some(&[sr, sg, sb, sa]), Some([dr, dg, db, da])) = (src.first_chunk::<4>(), dst.first_chunk_mut::<4>()) else {
        return;
    };
    if sa == 255 {
        (*dr, *dg, *db, *da) = (sr, sg, sb, sa);
        return;
    }
    let (sa, a) = (u32::from(sa), u32::from(*da));
    let out_a = sa * 255 + a * (255 - sa);
    if out_a == 0 {
        (*dr, *dg, *db, *da) = (0, 0, 0, 0);
        return;
    }
    let mix = |s: u8, d: u8| ((u32::from(s) * sa * 255 + u32::from(d) * a * (255 - sa) + out_a / 2) / out_a) as u8;
    (*dr, *dg, *db) = (mix(sr, *dr), mix(sg, *dg), mix(sb, *db));
    *da = out_a.div_ceil(255).min(255) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compose(info: &OverlayInfo, layers: &[RgbaImage]) -> RgbaImage {
        let mut out = canvas(info);
        for (layer, &offset) in layers.iter().zip(&info.offsets) {
            paint(&mut out, layer, offset);
        }
        out
    }

    fn compose16(info: &OverlayInfo, layers: &[RgbaImage16]) -> RgbaImage16 {
        let mut out = canvas16(info);
        for (layer, &offset) in layers.iter().zip(&info.offsets) {
            paint16(&mut out, layer, offset);
        }
        out
    }

    #[test]
    fn opaque_layer_replaces_canvas_at_16_bits() {
        let info = OverlayInfo {
            canvas_fill: [1, 2, 3, 0xFFFF],
            width: 2,
            height: 1,
            offsets: vec![(1, 0)],
        };
        let layer = RgbaImage16 {
            width: 2,
            height: 1,
            data: vec![9, 9, 9, 65535, 7, 7, 7, 65535],
        };
        let out = compose16(&info, &[layer]);
        assert_eq!(out.data, vec![1, 2, 3, 65535, 9, 9, 9, 65535]);
    }

    #[test]
    fn opaque_layer_replaces_canvas_and_clips() {
        let info = OverlayInfo {
            canvas_fill: [0, 0, 0, 0xFFFF],
            width: 2,
            height: 1,
            offsets: vec![(1, 0)],
        };
        let layer = RgbaImage {
            width: 2,
            height: 1,
            data: vec![9, 9, 9, 255, 7, 7, 7, 255],
        };
        let out = compose(&info, &[layer]);
        assert_eq!(out.data, vec![0, 0, 0, 255, 9, 9, 9, 255]);
    }

    #[test]
    fn half_transparent_blends() {
        let info = OverlayInfo {
            canvas_fill: [0, 0, 0, 0xFFFF],
            width: 1,
            height: 1,
            offsets: vec![(0, 0)],
        };
        let layer = RgbaImage {
            width: 1,
            height: 1,
            data: vec![200, 100, 0, 128],
        };
        let out = compose(&info, &[layer]);
        assert_eq!(out.data, vec![100, 50, 0, 255]);
    }
}
