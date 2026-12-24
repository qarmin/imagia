#![allow(unused_variables)]

#[rustfmt::skip]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bytes = std::fs::read("photo.jpg")?;
    let icc_profile = std::fs::read("profile.icc")?;
    let printer_icc = std::fs::read("printer.icc")?;
    let image = imagia::decode(&bytes)?;                                       // format from the header
    let small = imagia::decode_scaled(&bytes, imagia::Scale::Quarter)?;    // JPEG: in the DCT, others: averaging
    let jpeg = image.encode(imagia::Encode::Jpeg { quality: 90, subsampling: imagia::Subsampling::S420 })?;
    let png = image.to_png()?;
    let thumbnail = imagia::thumbnail(&bytes, 512, 90)?;                       // JPEG bytes
    let image = imagia::Decode::new(&bytes).limits(imagia::Limits::none()).run()?;
    let upright = imagia::Decode::new(&bytes).orient(true).run()?;           // applies the EXIF orientation
    let mut buffer = Vec::new();                                                 // kept between frames
    let info = imagia::Decode::new(&bytes).run_into(&mut buffer)?;             // pixels into a reused buffer; JPEG decodes straight into it
    let info = imagia::Decode::new(&bytes).run_rgba_into(&mut buffer)?;        // any image as RGBA8 for a GUI texture, JPEG straight into it
    let yuv = imagia::Decode::new(&bytes).run_yuv()?;                          // JPEG: Y, Cb, Cr planes in the file's sampling (I420 for 4:2:0), no RGB conversion
    let photo = imagia::decode_file("photo.cr2")?;                             // reads the file with a size limit, RAW by extension
    let thumb = imagia::thumbnail_image(&bytes, 512, 512)?;                    // upright, fits 512x512, thumb.original_width/height
    let rgba = thumb.image.into_rgba8();                                           // plain RGBA bytes, e.g. for a GUI buffer
    let lossless = imagia::auto_orient_jpeg(&bytes)?;                      // JPEG: turns it upright in the DCT domain, no re-encoding
    let frames = imagia::Decode::new(&bytes).frames()?;                        // GIF, APNG, WebP, JPEG XL, AVIF, HEIF: composed frames + delay_ms
    let animation = imagia::encode_frames(&frames, imagia::Encode::Webp, 0)?; // GIF, APNG, WebP, JPEG XL and AVIF write animations
    let meta = imagia::metadata(&bytes)?;                                       // raw exif, icc, xmp, cicp, orientation, dpi, comments
    let tagged = imagia::embed_metadata(&bytes, &meta)?;                       // writes exif, xmp and icc into JPEG, PNG, WebP, TIFF, JXL, JP2, HEIF, AVIF, EXR (no icc)
    let report = imagia::inspect(&bytes)?;                                      // EXIF, XMP, IPTC, comment, ICC blocks and where they are, headers only
    let clean = imagia::strip_metadata(&bytes, imagia::MetadataKinds::privacy())?; // drops EXIF, XMP, IPTC, comments; keeps ICC and orientation; borrowed when nothing was there
    let edited = imagia::edit_exif(&bytes, |exif| exif.set("Artist", "Me"))?;  // set or remove tags by name ("GPS:GPSLatitude"), no offsets to compute; also edit_xmp, edit_iptc
    let srgb = imagia::to_srgb(&image, &icc_profile)?;                         // matrix/TRC and gray ICC profiles to sRGB
    let print = imagia::convert_profile(&image, &icc_profile, &printer_icc)?;  // profile to profile: matrix/TRC, gray and B2A targets (RGB, CMYK)
    let hdr = imagia::decode_gain_map(&bytes)?.to_hdr(1.0)?;                   // Ultra HDR JPEG, HEIC/AVIF with a tmap gain map
    Ok(())
}
