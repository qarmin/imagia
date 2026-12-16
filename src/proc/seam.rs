use super::Gray;
use crate::{Error, Image, Result};

/// Gradient magnitude energy (`|dx| + |dy|` of the luminance, central differences with clamped borders).
fn energy(gray: &Gray) -> Vec<u64> {
    let (w, h) = (gray.w, gray.h);
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let dx = gray.at((x + 1).min(w - 1), y).abs_diff(gray.at(x.saturating_sub(1), y));
            let dy = gray.at(x, (y + 1).min(h - 1)).abs_diff(gray.at(x, y.saturating_sub(1)));
            out.push(u64::from(dx) + u64::from(dy));
        }
    }
    out
}

/// The x of the cheapest 8-connected top-to-bottom path through `cost` (row-major, `w` x `h`).
fn cheapest_path(cost: &[u64], w: usize, h: usize) -> Vec<u32> {
    let mut acc = cost.to_vec();
    for y in 1..h {
        for x in 0..w {
            let above = &acc[(y - 1) * w + x.saturating_sub(1)..(y - 1) * w + (x + 2).min(w)];
            acc[y * w + x] += above.iter().copied().min().unwrap_or(0);
        }
    }
    let last = &acc[(h - 1) * w..];
    let mut x = (0..w).min_by_key(|&x| last[x]).unwrap_or(0);
    let mut seam = vec![0u32; h];
    for y in (0..h).rev() {
        seam[y] = x as u32;
        if y > 0 {
            let row = (y - 1) * w;
            x = (x.saturating_sub(1)..(x + 2).min(w))
                .min_by_key(|&nx| acc[row + nx])
                .unwrap_or(x);
        }
    }
    seam
}

fn check_size(image: &Image, name: &str) -> Result<()> {
    if image.width() < 2 || image.height() < 2 {
        return Err(Error::InvalidArgument(format!(
            "{name}: the image needs at least 2x2 pixels"
        )));
    }
    Ok(())
}

/// The lowest energy vertical seam: for every row the x of the seam pixel, neighbouring rows differ by at most 1.
pub fn find_vertical_seam(image: &Image) -> Result<Vec<u32>> {
    check_size(image, "find_vertical_seam")?;
    let gray = Gray::of(image);
    Ok(cheapest_path(&energy(&gray), gray.w, gray.h))
}

/// The lowest energy horizontal seam: for every column the y of the seam pixel.
pub fn find_horizontal_seam(image: &Image) -> Result<Vec<u32>> {
    check_size(image, "find_horizontal_seam")?;
    let gray = Gray::of(image);
    let (w, h) = (gray.w, gray.h);
    let e = energy(&gray);
    let transposed: Vec<u64> = (0..w)
        .flat_map(|x| (0..h).map(move |y| (x, y)))
        .map(|(x, y)| e[y * w + x])
        .collect();
    Ok(cheapest_path(&transposed, h, w))
}

/// Removes the pixels of a vertical seam (one x per row), making the image one pixel narrower.
pub fn remove_vertical_seam(image: &Image, seam: &[u32]) -> Result<Image> {
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    if seam.len() != h || seam.iter().any(|&x| x as usize >= w) || w < 2 {
        return Err(Error::InvalidArgument(
            "remove_vertical_seam: the seam needs one x inside the image per row".into(),
        ));
    }
    let samples = image.samples_u16();
    let mut out = Vec::with_capacity((w - 1) * h * c);
    for (y, &sx) in seam.iter().enumerate() {
        let row = &samples[y * w * c..(y + 1) * w * c];
        out.extend_from_slice(&row[..sx as usize * c]);
        out.extend_from_slice(&row[(sx as usize + 1) * c..]);
    }
    Image::from_samples(image.width() - 1, image.height(), image.bits(), image.color(), out)
}

/// Removes the pixels of a horizontal seam (one y per column), making the image one pixel shorter.
pub fn remove_horizontal_seam(image: &Image, seam: &[u32]) -> Result<Image> {
    let (w, h, c) = (image.width() as usize, image.height() as usize, image.channels());
    if seam.len() != w || seam.iter().any(|&y| y as usize >= h) || h < 2 {
        return Err(Error::InvalidArgument(
            "remove_horizontal_seam: the seam needs one y inside the image per column".into(),
        ));
    }
    let samples = image.samples_u16();
    let mut out = Vec::with_capacity(w * (h - 1) * c);
    for y in 0..h {
        for (x, &sy) in seam.iter().enumerate() {
            if y != sy as usize {
                out.extend_from_slice(&samples[(y * w + x) * c..(y * w + x + 1) * c]);
            }
        }
    }
    Image::from_samples(image.width(), image.height() - 1, image.bits(), image.color(), out)
}

/// Content aware resize to `new_width` x `new_height` (not larger than the image) by repeatedly removing the lowest
/// energy seam.
pub fn seam_carve(image: &Image, new_width: u32, new_height: u32) -> Result<Image> {
    if new_width == 0 || new_height == 0 || new_width > image.width() || new_height > image.height() {
        return Err(Error::InvalidArgument(
            "seam_carve: the target size must be non-zero and not larger than the image".into(),
        ));
    }
    let mut current = image.clone();
    while current.width() > new_width {
        let seam = find_vertical_seam(&current)?;
        current = remove_vertical_seam(&current, &seam)?;
    }
    while current.height() > new_height {
        let seam = find_horizontal_seam(&current)?;
        current = remove_horizontal_seam(&current, &seam)?;
    }
    Ok(current)
}
