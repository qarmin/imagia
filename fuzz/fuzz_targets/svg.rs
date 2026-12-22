#![no_main]

use imagia::{Decode, Format, Limits, Scale};

const LIMITS: Limits = Limits { max_side: 4096, max_pixels: 1 << 22, max_bytes: 1 << 26 };
const FRAME_TIMES: [f64; 3] = [0.0, 1.5, 100.0];

libfuzzer_sys::fuzz_target!(|data: &[u8]| {
    let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).run();
    let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).render_size(64, 64).run();
    let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).scale(Scale::Quarter).run();
    for time in FRAME_TIMES {
        let _ = Decode::new(data).format(Format::Svg).limits(LIMITS).svg_time(time).render_size(32, 32).run();
    }
    if let Ok(tree) = Decode::new(data).format(Format::Svg).limits(LIMITS).svg_tree() {
        let _ = tree.animation_duration();
        let _ = tree.colors();
        let _ = tree.shapes();
        let _ = tree.element_at(1.0, 1.0);
        let _ = tree.elements_at(1.0, 1.0);
        for element in tree.elements().iter().take(4) {
            let _ = tree.text_layout(&element.id);
            let _ = tree.text_index_at(&element.id, 1.0, 1.0);
            let _ = tree.text_caret_at(&element.id, 1.0, 1.0);
            let _ = tree.text_lines(&element.id);
            let _ = tree.render_element_in_context(&element.id, 16, 16, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        }
        let _ = tree.render_recoloured(16, 16, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], |[r, g, b, a]| [b, g, r, a]);
    }
});
