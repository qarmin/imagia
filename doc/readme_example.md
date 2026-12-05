```no_run
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let bytes = std::fs::read("photo.jpg")?;
# let icc_profile = std::fs::read("profile.icc")?;
let image = imgalifier::decode(&bytes)?;                                       // format from the header
let small = imgalifier::decode_scaled(&bytes, imgalifier::Scale::Quarter)?;    // JPEG: in the DCT, others: averaging
let jpeg = image.encode(imgalifier::Encode::Jpeg { quality: 90, subsampling: imgalifier::Subsampling::S420 })?;
let png = image.to_png()?;
let thumbnail = imgalifier::thumbnail(&bytes, 512, 90)?;                       // JPEG bytes
let image = imgalifier::Decode::new(&bytes).limits(imgalifier::Limits::default()).run()?;
let upright = imgalifier::Decode::new(&bytes).orient(true).run()?;           // applies the EXIF orientation
let lossless = imgalifier::auto_orient_jpeg(&bytes)?;                      // JPEG: turns it upright in the DCT domain, no re-encoding
let frames = imgalifier::Decode::new(&bytes).frames()?;                        // GIF, APNG, WebP, JPEG XL: composed frames + delay_ms
let animation = imgalifier::encode_frames(&frames, imgalifier::Encode::Webp, 0)?; // GIF, APNG, WebP and JPEG XL write animations
let meta = imgalifier::metadata(&bytes)?;                                       // raw exif, icc, xmp, cicp, orientation, comments
let tagged = imgalifier::embed_metadata(&bytes, &meta)?;                       // writes exif, xmp and icc into JPEG, PNG, WebP, TIFF, JXL, HEIF, AVIF
let note = meta.maker_note();                                                   // camera MakerNote entries (Nikon, Canon, Sony, ...)
let srgb = imgalifier::to_srgb(&image, &icc_profile)?;                         // matrix/TRC and gray ICC profiles to sRGB
let hdr = imgalifier::decode_gain_map(&bytes)?.to_hdr(1.0)?;                   // Ultra HDR JPEG, HEIC/AVIF with a tmap gain map
# Ok(())
# }
```
