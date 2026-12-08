// jlsdec in.jls out.pnm: CharLS decode to P5/P6 (16-bit big endian above 8 bits).
#include <charls/charls.hpp>
#include <fstream>
#include <iterator>
#include <vector>
int main(int argc, char** argv) {
    if (argc < 3) return 2;
    std::ifstream in(argv[1], std::ios::binary);
    std::vector<uint8_t> src((std::istreambuf_iterator<char>(in)), {});
    charls::jpegls_decoder dec(src, true);
    auto info = dec.frame_info();
    std::vector<uint8_t> data(dec.get_destination_size());
    dec.decode(data);
    int bps = info.bits_per_sample > 8 ? 2 : 1;
    if (bps == 2) for (size_t i = 0; i < data.size(); i += 2) std::swap(data[i], data[i + 1]);
    std::ofstream out(argv[2], std::ios::binary);
    out << (info.component_count == 3 ? "P6" : "P5") << "\n" << info.width << " " << info.height << "\n" << ((1 << info.bits_per_sample) - 1) << "\n";
    out.write(reinterpret_cast<char*>(data.data()), data.size());
}
