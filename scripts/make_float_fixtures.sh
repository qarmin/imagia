#!/usr/bin/env bash
# The same half-float picture (tests/data/exr/half-rgba-zip.exr, with values above 1.0) written by oiiotool as PFM, FITS
# (BITPIX -32) and TIFF (32-bit float); tests/all/float_images.rs checks that every reader returns the same floats.
set -euo pipefail
cd "$(dirname "$0")/.."
src=tests/data/exr/half-rgba-zip.exr
out=tests/data/float
oiiotool $src --ch R,G,B -o $out/rgb.pfm
python3 -I - $out/rgb.pfm $out/gray.fits <<'PY'
import struct, sys
data = open(sys.argv[1], 'rb').read()
magic, size, scale, body = data.split(b'\n', 3)
w, h = map(int, size.split())
red = struct.unpack('<' + 'f' * (w * h * 3), body[: w * h * 12])[0::3]
cards = [b'SIMPLE  =                    T', b'BITPIX  =                  -32', b'NAXIS   =                    2',
         b'NAXIS1  = %20d' % w, b'NAXIS2  = %20d' % h, b'END']
header = b''.join(c.ljust(80) for c in cards).ljust(2880)
# FITS rows run bottom to top, like PFM
payload = struct.pack('>' + 'f' * (w * h), *red).ljust(2880 * ((w * h * 4 + 2879) // 2880), b'\0')
open(sys.argv[2], 'wb').write(header + payload)
PY
oiiotool $src --ch R,G,B -d float --compression zip -o $out/rgb.tif
oiiotool $src --ch R,G,B,A -d float --compression lzw -o $out/rgba.tif
