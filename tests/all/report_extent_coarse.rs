//! Cut interlaced and progressive files: the picture is coarse instead of full of holes, and `Decode::run_report` counts the rows it covers.
#![allow(clippy::unwrap_used)]

use imagia::{ColorType, Decode, Encode, Extent, Format, Image, Verdict};

const WIDTH: usize = 21;
const HEIGHT: usize = 19;

fn noise(len: usize) -> Vec<u8> {
    let mut state = 7_u32;
    (0..len)
        .map(|_| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 16) as u8
        })
        .collect()
}

fn chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    let mut crc = !0u32;
    for &b in kind.iter().chain(body) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                0xEDB8_8320 ^ (crc >> 1)
            } else {
                crc >> 1
            };
        }
    }
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    out.extend_from_slice(&(!crc).to_be_bytes());
}

/// First column, first row, column distance and row distance of the Adam7 passes (PNG specification, 8.2).
const ADAM7: [(usize, usize, usize, usize); 7] = [
    (0, 0, 8, 8),
    (4, 0, 8, 8),
    (0, 4, 4, 8),
    (2, 0, 4, 4),
    (0, 2, 2, 4),
    (1, 0, 2, 2),
    (0, 1, 1, 2),
];

/// An interlaced gray PNG with stored deflate data, cut after `rows` rows of the passes.
fn cut_png(pixels: &[u8], bytes_per_sample: usize, rows: usize) -> Vec<u8> {
    let mut raw = Vec::new();
    let mut kept = 0;
    let mut seen = 0;
    for (x0, y0, dx, dy) in ADAM7 {
        for y in (y0..HEIGHT).step_by(dy) {
            raw.push(0);
            for x in (x0..WIDTH).step_by(dx) {
                let at = (y * WIDTH + x) * bytes_per_sample;
                raw.extend_from_slice(&pixels[at..at + bytes_per_sample]);
            }
            seen += 1;
            if seen == rows {
                kept = raw.len();
            }
        }
    }
    let length = raw.len() as u16;
    let mut zlib = vec![0x78, 0x01, 0x01];
    zlib.extend_from_slice(&length.to_le_bytes());
    zlib.extend_from_slice(&(!length).to_le_bytes());
    let stored_at = zlib.len();
    zlib.extend_from_slice(&raw);
    zlib.extend_from_slice(&[0; 4]);
    let mut header = Vec::new();
    header.extend_from_slice(&(WIDTH as u32).to_be_bytes());
    header.extend_from_slice(&(HEIGHT as u32).to_be_bytes());
    header.extend_from_slice(&[8 * bytes_per_sample as u8, 0, 0, 0, 1]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, *b"IHDR", &header);
    let data = out.len() + 8;
    chunk(&mut out, *b"IDAT", &zlib);
    // with the filter byte of the next row, which is not complete
    out.truncate(data + stored_at + kept + 1);
    out
}

/// The picture a viewer shows after `rows` rows of the passes: every pixel read fills its block until a later pass
/// brings a closer one (PNG specification, 8.2; `png_combine_row` of libpng).
fn progressive_display<T: Copy + Default>(pixels: &[T], rows: usize) -> Vec<T> {
    let blocks = [(8, 8), (4, 8), (4, 4), (2, 4), (2, 2), (1, 2), (1, 1)];
    let mut shown = vec![T::default(); WIDTH * HEIGHT];
    let mut left = rows;
    for ((x0, y0, dx, dy), (bw, bh)) in ADAM7.into_iter().zip(blocks) {
        for y in (y0..HEIGHT).step_by(dy) {
            if left == 0 {
                return shown;
            }
            left -= 1;
            for x in (x0..WIDTH).step_by(dx) {
                for row in y..(y + bh).min(HEIGHT) {
                    for column in x..(x + bw).min(WIDTH) {
                        shown[row * WIDTH + column] = pixels[y * WIDTH + x];
                    }
                }
            }
        }
    }
    shown
}

fn png_rows() -> usize {
    ADAM7
        .iter()
        .map(|&(_, y0, _, dy)| (y0..HEIGHT).step_by(dy).count())
        .sum()
}

fn expected_extent(rows: usize) -> Extent {
    Extent {
        valid_rows: (rows * 8).min(HEIGHT),
        total_rows: HEIGHT,
        bottom_up: false,
    }
}

#[test]
fn cut_interlaced_png_shows_blocks_of_the_passes_read() {
    let pixels = noise(WIDTH * HEIGHT);
    for rows in 1..png_rows() {
        let report = Decode::new(&cut_png(&pixels, 1, rows)).format(Format::Png).run_report();
        assert_eq!(report.verdict, Verdict::Partial, "{rows} rows");
        assert_eq!(
            report.image.unwrap().as_u8().unwrap(),
            progressive_display(&pixels, rows),
            "{rows} rows"
        );
        assert_eq!(report.extent, Some(expected_extent(rows)), "{rows} rows");
    }
}

#[test]
fn cut_interlaced_16_bit_png_shows_blocks_of_the_passes_read() {
    let bytes = noise(WIDTH * HEIGHT * 2);
    let samples: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&b| u16::from_be_bytes(b))
        .collect();
    for rows in [1, 4, 9, 20] {
        let image = Decode::new(&cut_png(&bytes, 2, rows))
            .format(Format::Png)
            .partial(true)
            .run()
            .unwrap();
        assert_eq!(
            image.as_u16().unwrap(),
            progressive_display(&samples, rows),
            "{rows} rows"
        );
    }
}

/// An interlaced GIF whose data ends after `rows` stored rows.
fn cut_gif(pixels: &[u8], rows: usize) -> Vec<u8> {
    let stored: Vec<u8> = gif_rows()
        .take(rows)
        .flat_map(|(y, _)| pixels[y * WIDTH..(y + 1) * WIDTH].to_vec())
        .collect();
    let mut bytes = Image::from_u8(WIDTH as u32, rows as u32, ColorType::Gray, stored)
        .unwrap()
        .encode(Encode::Gif)
        .unwrap();
    let height = (HEIGHT as u16).to_le_bytes();
    bytes[8..10].copy_from_slice(&height);
    let size = [WIDTH as u8, 0, rows as u8, 0];
    let descriptor = bytes
        .windows(9)
        .position(|w| w[..5] == [0x2C, 0, 0, 0, 0] && w[5..] == size)
        .unwrap();
    bytes[descriptor + 7..descriptor + 9].copy_from_slice(&height);
    bytes[descriptor + 9] |= 0x40;
    bytes
}

/// The rows of an interlaced GIF as they are stored, with the rows each one stands for until later ones come.
fn gif_rows() -> impl Iterator<Item = (usize, usize)> {
    [(0, 8, 8), (4, 8, 4), (2, 4, 2), (1, 2, 1)]
        .into_iter()
        .flat_map(|(start, step, stands_for)| (start..HEIGHT).step_by(step).map(move |y| (y, stands_for)))
}

#[test]
fn cut_interlaced_gif_repeats_the_rows_read() {
    // few levels, so that the palette is exact
    let pixels: Vec<u8> = noise(WIDTH * HEIGHT).iter().map(|v| v & 0xF0).collect();
    for rows in 1..HEIGHT {
        let report = Decode::new(&cut_gif(&pixels, rows)).format(Format::Gif).run_report();
        assert_eq!(report.verdict, Verdict::Partial, "{rows} rows");
        let covered = (rows * 8).min(HEIGHT);
        assert_eq!(report.extent, Some(expected_extent(rows)), "{rows} rows");
        let mut shown = vec![0; WIDTH * HEIGHT];
        for (y, stands_for) in gif_rows().take(rows) {
            for row in y..(y + stands_for).min(HEIGHT) {
                shown[row * WIDTH..(row + 1) * WIDTH].copy_from_slice(&pixels[y * WIDTH..(y + 1) * WIDTH]);
            }
        }
        let image = report.image.unwrap();
        assert_eq!(
            image.as_u8().unwrap()[..covered * WIDTH],
            shown[..covered * WIDTH],
            "{rows} rows"
        );
    }
}

#[test]
fn a_cut_gif_frame_keeps_the_rows_of_the_frame_before() {
    let frame = |value: u8| imagia::Frame {
        image: Image::from_u8(
            WIDTH as u32,
            HEIGHT as u32,
            ColorType::Gray,
            vec![value; WIDTH * HEIGHT],
        )
        .unwrap(),
        delay_ms: 100,
    };
    let mut bytes = imagia::encode_frames(&[frame(200), frame(90)], Encode::Gif, 0).unwrap();
    let last = bytes.windows(5).rposition(|w| w == [0x2C, 0, 0, 0, 0]).unwrap();
    let table = 3 * (2 << (bytes[last + 9] & 7)) * usize::from(bytes[last + 9] >> 7);
    // the first bytes of the image data and nothing after them
    bytes.truncate(last + 10 + table + 2 + 4);
    let frames = Decode::new(&bytes).partial(true).frames().unwrap();
    assert_eq!(frames.len(), 2);
    let grays: Vec<u8> = frames[1].image.as_u8().unwrap().chunks(4).map(|p| p[0]).collect();
    let read = grays.iter().take_while(|&&v| v == 90).count();
    assert!((1..WIDTH * HEIGHT).contains(&read), "{read}");
    assert!(grays[read..].iter().all(|&v| v == 200), "{grays:?}");
}

fn scan_starts(bytes: &[u8]) -> Vec<usize> {
    bytes
        .windows(2)
        .enumerate()
        .filter(|(_, w)| *w == [0xFF, 0xDA])
        .map(|(at, _)| at)
        .collect()
}

#[test]
fn cut_progressive_jpeg_counts_the_rows_of_its_first_scan() {
    let (width, height) = (96, 80);
    let image = Image::from_u8(width, height, ColorType::Rgb, noise((width * height * 3) as usize)).unwrap();
    let bytes = image
        .encode(Encode::JpegProgressive {
            quality: 90,
            subsampling: imagia::Subsampling::S420,
        })
        .unwrap();
    let scans = scan_starts(&bytes);
    let report = |end: usize| Decode::new(&bytes[..end]).format(Format::Jpeg).run_report();
    let rows = |image: &Image, count: usize| image.as_u8().unwrap()[..count * width as usize * 3].to_vec();

    // a file without its last scans is one that the default decode takes
    let first_only = report(scans[1]);
    assert_eq!(first_only.verdict, Verdict::Tolerated);
    let coarse = first_only.image.unwrap();
    let mut previous = 0;
    // the first scan ends at the tables of the second one
    let tables = bytes[scans[0]..].windows(2).position(|w| w == [0xFF, 0xC4]).unwrap();
    for end in (scans[0] + 40..scans[0] + tables - 8).step_by(7) {
        let cut = report(end);
        assert_eq!(cut.verdict, Verdict::Partial, "{end}");
        let extent = cut.extent.unwrap();
        assert_eq!(extent.total_rows, height as usize);
        assert!(extent.valid_rows >= previous, "{end}: {extent:?} after {previous}");
        previous = extent.valid_rows;
        assert_eq!(
            rows(&cut.image.unwrap(), extent.valid_rows),
            rows(&coarse, extent.valid_rows),
            "{end}"
        );
    }
    assert!((height as usize / 2..height as usize).contains(&previous), "{previous}");
    // the AC scans only refine
    let refined = report(scans[2] + 60);
    assert!(
        refined.extent.is_none_or(|e| e.valid_rows == height as usize),
        "{refined:?}"
    );
}

/// `Decode::orient` turns the picture, so the rows of the file are the last rows of the result.
#[test]
fn rows_of_an_upside_down_picture_are_counted_from_the_bottom() {
    const ROTATE_180: u8 = 3;
    let exif = [
        b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, ROTATE_180, 0, 0, 0, 0, 0, 0,
    ];
    let pixels = noise(WIDTH * HEIGHT);
    let image = Image::from_u8(WIDTH as u32, HEIGHT as u32, ColorType::Gray, pixels.clone()).unwrap();
    let plain = image.encode(Encode::Png).unwrap();
    let mut bytes = plain[..33].to_vec();
    chunk(&mut bytes, *b"eXIf", &exif);
    bytes.extend_from_slice(&plain[33..33 + (plain.len() - 33) / 2]);
    let report = Decode::new(&bytes).format(Format::Png).orient(true).run_report();
    let extent = report.extent.unwrap();
    assert!(extent.bottom_up);
    assert!((1..HEIGHT).contains(&extent.valid_rows), "{extent:?}");
    let shown = report.image.unwrap();
    let read = extent.valid_rows * WIDTH;
    let last: Vec<u8> = shown.as_u8().unwrap().iter().rev().take(read).copied().collect();
    assert_eq!(last, pixels[..read]);
}
