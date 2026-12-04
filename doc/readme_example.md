```no_run
# fn main() -> Result<(), Box<dyn std::error::Error>> {
# let bytes = std::fs::read("photo.jpg")?;
let image = imgalifier::decode(&bytes)?;                                       // format from the header
let small = imgalifier::decode_scaled(&bytes, imgalifier::Scale::Quarter)?;    // JPEG: in the DCT, others: averaging
let jpeg = image.encode(imgalifier::Encode::Jpeg { quality: 90, subsampling: imgalifier::Subsampling::S420 })?;
let png = image.to_png()?;
let thumbnail = imgalifier::thumbnail(&bytes, 512, 90)?;                       // JPEG bytes
let image = imgalifier::Decode::new(&bytes).limits(imgalifier::Limits::default()).run()?;
let upright = imgalifier::Decode::new(&bytes).orient(true).run()?;           // applies the EXIF orientation
let lossless = imgalifier::auto_orient_jpeg(&bytes)?;                      // JPEG: turns it upright in the DCT domain, no re-encoding
let frames = imgalifier::Decode::new(&bytes).frames()?;                        // GIF, APNG, WebP: composed RGBA frames + delay_ms
let meta = imgalifier::metadata(&bytes)?;                                       // raw exif, icc, xmp and the orientation
# Ok(())
# }
```
