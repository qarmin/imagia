// jlsenc in.pnm out.jls near ilv hp map: CharLS encoder with HP colour transform (0-3) and, when map is 1 or 2, a
// mapping table with entries of that many bytes (entry i = 3 * i + 7, gray input samples are the indices).
#include <charls/charls.hpp>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <sstream>
#include <vector>
int main(int argc, char** argv) {
    if (argc < 7) return 2;
    std::ifstream in(argv[1], std::ios::binary);
    std::string magic; int w, h, maxv; in >> magic >> w >> h >> maxv; in.get();
    int c = magic == "P6" ? 3 : 1, bps = maxv > 255 ? 2 : 1, bits = 0;
    while ((1 << bits) <= maxv) bits++;
    std::vector<uint8_t> raw((std::istreambuf_iterator<char>(in)), {});
    raw.resize(size_t(w) * h * c * bps);
    if (bps == 2) for (size_t i = 0; i < raw.size(); i += 2) std::swap(raw[i], raw[i + 1]);
    int near = atoi(argv[3]), ilv = atoi(argv[4]), hp = atoi(argv[5]), map = atoi(argv[6]);
    charls::jpegls_encoder enc;
    enc.frame_info({uint32_t(w), uint32_t(h), bits, c});
    enc.near_lossless(near);
    if (c == 3) enc.interleave_mode(charls::interleave_mode(ilv));
    if (hp) enc.color_transformation(charls::color_transformation(hp));
    std::vector<uint8_t> dest(raw.size() * 2 + 4096);
    enc.destination(dest);
    if (map) {
        std::vector<uint8_t> table;
        for (int i = 0; i <= maxv; i++) {
            int v = 3 * i + 7;
            if (map == 2) table.push_back(uint8_t(v >> 8));
            table.push_back(uint8_t(v));
        }
        enc.write_mapping_table(1, map, table);
        for (int i = 0; i < c; i++) enc.set_mapping_table_id(i, 1);
    }
    size_t n = enc.encode(raw);
    std::ofstream(argv[2], std::ios::binary).write(reinterpret_cast<char*>(dest.data()), n);
}
