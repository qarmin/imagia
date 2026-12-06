#![no_main]

use imgalifier::{Decode, Limits};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };

fn decode(data: &[u8], threads: usize, partial: bool) -> Result<imgalifier::Image, imgalifier::Error> {
    Decode::new(data).limits(LIMITS).threads(threads).partial(partial).run()
}

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    if imgalifier::Format::detect(data) == Some(imgalifier::Format::Raw) {
        return;
    }
    for partial in [false, true] {
        let serial = decode(data, 1, partial);
        let threaded = decode(data, 4, partial);
        match (serial, threaded) {
            (Ok(a), Ok(b)) => assert!(a == b, "threaded decode differs from the serial one (partial = {partial})"),
            (Err(_), Err(_)) => {}
            (Ok(_), Err(e)) => panic!("only the threaded decode failed (partial = {partial}): {e:?}"),
            (Err(e), Ok(_)) => panic!("only the serial decode failed (partial = {partial}): {e:?}"),
        }
    }
});
