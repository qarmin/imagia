#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <exception>
#include <vector>

#include "openjph/ojph_codestream.h"
#include "openjph/ojph_file.h"
#include "openjph/ojph_mem.h"
#include "openjph/ojph_params.h"

// Samples are pixel-interleaved u16, as the Rust side keeps them.
extern "C" int ojph_shim_encode(const uint16_t* samples, uint32_t width, uint32_t height, uint32_t comps,
                                uint32_t bits, uint32_t decompositions, uint32_t block_w, uint32_t block_h,
                                int rpcl, int color_transform, uint8_t** out, size_t* out_len) {
  try {
    ojph::codestream cs;
    ojph::param_siz siz = cs.access_siz();
    siz.set_image_extent(ojph::point(width, height));
    siz.set_num_components(comps);
    for (uint32_t c = 0; c < comps; ++c) siz.set_component(c, ojph::point(1, 1), bits, false);
    ojph::param_cod cod = cs.access_cod();
    cod.set_num_decomposition(decompositions);
    cod.set_block_dims(block_w, block_h);
    cod.set_progression_order(rpcl ? "RPCL" : "LRCP");
    cod.set_color_transform(comps == 3 && color_transform);
    cod.set_reversible(true);
    cs.set_planar(false);
    ojph::mem_outfile file;
    file.open();
    cs.write_headers(&file);
    ojph::ui32 next_comp;
    ojph::line_buf* line = cs.exchange(nullptr, next_comp);
    for (uint32_t y = 0; y < height; ++y) {
      for (uint32_t c = 0; c < comps; ++c) {
        const uint16_t* row = samples + (size_t)y * width * comps + next_comp;
        ojph::si32* dst = line->i32;
        for (uint32_t x = 0; x < width; ++x) dst[x] = row[(size_t)x * comps];
        line = cs.exchange(line, next_comp);
      }
    }
    cs.flush();
    size_t len = (size_t)file.tell();
    *out = (uint8_t*)malloc(len);
    memcpy(*out, file.get_data(), len);
    *out_len = len;
    cs.close();
    return 0;
  } catch (const std::exception&) {
    return 1;
  }
}

extern "C" int ojph_shim_decode(const uint8_t* data, size_t len, uint16_t* samples, uint32_t width,
                                uint32_t height, uint32_t comps) {
  try {
    ojph::mem_infile file;
    file.open(data, len);
    ojph::codestream cs;
    cs.read_headers(&file);
    ojph::param_siz siz = cs.access_siz();
    if (siz.get_num_components() != comps || siz.get_image_extent().x != width || siz.get_image_extent().y != height)
      return 2;
    cs.create();
    std::vector<uint32_t> rows(comps, 0);
    for (size_t n = 0; n < (size_t)height * comps; ++n) {
      ojph::ui32 comp;
      ojph::line_buf* line = cs.pull(comp);
      uint32_t y = rows[comp]++;
      uint16_t* row = samples + (size_t)y * width * comps + comp;
      const ojph::si32* src = line->i32;
      for (uint32_t x = 0; x < width; ++x) {
        if (src[x] < 0 || src[x] > 65535) return 3;
        row[(size_t)x * comps] = (uint16_t)src[x];
      }
    }
    cs.close();
    return 0;
  } catch (const std::exception&) {
    return 1;
  }
}

extern "C" void ojph_shim_free(uint8_t* p) { free(p); }
