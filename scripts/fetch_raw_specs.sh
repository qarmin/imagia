#!/usr/bin/env bash
# Downloads the public format documents the clean-room raw decoder is written from into tmp/specs/raw/ (not committed:
# the documents are copyrighted by their publishers, only the download recipe is in the repository).
set -euo pipefail
cd "$(dirname "$0")/.."
out=tmp/specs/raw
mkdir -p "$out"
get() {
    local name=$1 url=$2
    [ -s "$out/$name" ] && return 0
    curl -fsSL --max-time 120 -o "$out/$name" "$url" && echo "ok   $name" || { rm -f "$out/$name"; echo "FAIL $name ($url)"; }
}
get dng_spec_1_7_1_0.pdf https://helpx.adobe.com/content/dam/help/en/photoshop/pdf/DNG_Spec_1_7_1_0.pdf
get tiff6.pdf https://download.osgeo.org/libtiff/doc/TIFF6.pdf
get t81.pdf https://www.w3.org/Graphics/JPEG/itu-t81.pdf
get canon_cr3.md https://raw.githubusercontent.com/lclevy/canon_cr3/master/readme.md
get canon_cr2.html http://lclevy.free.fr/cr2/
get us20160323602a1.html https://patents.google.com/patent/US20160323602A1/en
for maker in DNG Canon Nikon Sony Olympus Panasonic Pentax Samsung FujiFilm; do
    get "tags_$maker.html" "https://exiftool.org/TagNames/$maker.html"
done
