#!/bin/bash
# JPEG XL files with rarely used cjxl options and their decoding by djxl, for tests/all/jxl_libjxl.rs (needs cjxl, djxl, ImageMagick, ffmpeg).
set -euo pipefail
out="$(cd "$(dirname "$0")/.." && pwd)/tests/data/jxl_libjxl"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$out"
cd "$tmp"

magick -size 40x28 -seed 3 plasma:red-blue -depth 8 PNG24:rgb.png
magick -size 40x40 -seed 7 xc:gray -attenuate 3 +noise Random -depth 8 PNG24:random.png
magick -size 37x26 gradient:yellow-navy -depth 8 PNG24:gradient.png
magick rgb.png -colorspace Gray -depth 8 PNG:gray.png
magick rgb.png \( -size 40x28 radial-gradient:white-black \) -compose CopyOpacity -composite -depth 8 PNG32:rgba.png
magick -size 200x60 xc:white -fill navy -pointsize 14 -gravity center \
    -annotate 0 "abcabc aabbcc abc\nabcabc bacabac cab\nabcabc aabbcc abc" -colorspace Gray -depth 8 PNG:text.png
letters="ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghkmnopqrstuvwxyz0123456789"
magick -size 1000x22 xc:white -fill navy -pointsize 13 -gravity center -annotate 0 "$letters $letters" -depth 8 PNG24:line.png
magick -delay 10 -size 40x28 -seed 1 plasma:red-blue -seed 2 plasma:green-white -seed 3 plasma:yellow-navy -loop 0 anim.gif
# One row of 8x8 blocks: cjxl stops when the LF image of the cropped frame has fewer rows than the one of the whole image.
magick -delay 10 -dispose none -size 40x8 -seed 1 plasma:red-blue \
    \( -size 16x6 -seed 2 plasma:yellow-navy -set page 40x8+12+1 \) -loop 0 cropped.gif
ffmpeg -v error -i cropped.gif -f apng cropped.apng

rgb="--disable_perceptual_optimizations"
fixture() {
    local name="$1" source="$2" reference="$1.png"
    shift 2
    case "$source" in *.gif | *.apng) reference="$name.apng" ;; esac
    # cjxl 0.11.1 built with assertions fails now and then on images that are not XYB encoded.
    local attempts=0
    until cjxl --quiet "$source" "$out/$name.jxl" "$@"; do
        attempts=$((attempts + 1))
        if [ "$attempts" -ge 50 ]; then
            echo "cannot encode $name" >&2
            exit 1
        fi
    done
    djxl --quiet "$out/$name.jxl" "$reference"
    mv "$reference" "$out/$name.png"
}
fixture lf_frame_rgb rgb.png -d 1 -e 4 --progressive_dc=1 $rgb
fixture lf_frame_cropped cropped.apng -d 1 --progressive_dc=1
fixture delta_palette random.png -d 0 -e 5 --modular_lossy_palette
fixture palette_index_past_the_end gradient.png -d 25 -e 4 -m 1 --progressive_ac $rgb
fixture noise_resampled rgb.png -d 1 --resampling=2 --photon_noise_iso=6400
fixture noise_lf_frame rgb.png -d 1 --progressive_dc=1 --photon_noise_iso=6400
fixture noise_gray_rgb gray.png -d 0.3 -e 1 --photon_noise_iso=6400 $rgb
fixture noise_modular_rgb rgb.png -d 1 -e 4 -m 1 --photon_noise_iso=6400 $rgb
fixture noise_animation anim.gif -d 1 --photon_noise_iso=6400
fixture alpha_resampled_more rgba.png -d 1 --resampling=2 --ec_resampling=8
fixture patches_gray_rgb text.png -d 1 -e 7 --patches=1 $rgb
fixture patches_larger_than_the_image line.png -d 0 -e 7 --patches=1
ls -la "$out"
