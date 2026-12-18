#!/bin/bash
# Size and PSNR of the lossy WebP encoder against cwebp: webp_compare.sh image.png (needs cwebp, dwebp, cargo build --release --all-features --examples)
img=$1
mkdir -p tmp/webp_compare
for q in 30 50 70 90; do
  ./target/release/examples/webp_lossy_probe $img $q tmp/webp_compare/o.webp
  dwebp tmp/webp_compare/o.webp -o tmp/webp_compare/o.png >/dev/null 2>&1
  op=$(./target/release/examples/psnr $img tmp/webp_compare/o.png)
  cwebp -q $q -m 4 $img -o tmp/webp_compare/c.webp >/dev/null 2>&1
  dwebp tmp/webp_compare/c.webp -o tmp/webp_compare/c.png >/dev/null 2>&1
  cp_=$(./target/release/examples/psnr $img tmp/webp_compare/c.png)
  echo "q$q ours $(stat -c%s tmp/webp_compare/o.webp) $op dB   cwebp $(stat -c%s tmp/webp_compare/c.webp) $cp_ dB"
done
