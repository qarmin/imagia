"""Every encapsulated DICOM file under the given directories: the first four frames decoded by imagia
(`examples/dicom_frame`) and by pydicom's pixel handlers (pylibjpeg-libjpeg, -openjpeg, -rle), samples compared.

Usage: uv run --no-project --with pydicom --with numpy --with pylibjpeg --with pylibjpeg-libjpeg
    --with pylibjpeg-openjpeg --with pylibjpeg-rle python3 -I scripts/verify_dicom_pydicom.py
    target/release/examples/dicom_frame WORKDIR DIR...
With `--dcmtk` first, only the JPEG syntaxes are checked and the reference is DCMTK's `dcmdjpeg` (libijg) instead of
pydicom's handlers.
DIR: pydicom's own `data/test_files` and a clone of github.com/pydicom/pydicom-data (`data_store/data`).
Build first: cargo build --release --example dicom_frame --features dicom-rs
"""

import collections
import os
import subprocess
import sys

import numpy as np
import pydicom
from pydicom.encaps import generate_frames

dcmtk = sys.argv[1] == "--dcmtk"
if dcmtk:
    sys.argv.pop(1)
binary, work = sys.argv[1], sys.argv[2]
summary = collections.Counter()
for root in sys.argv[3:]:
    for dirpath, _, files in os.walk(root):
        for f in sorted(files):
            path = os.path.join(dirpath, f)
            try:
                ds = pydicom.dcmread(path)
                ts = str(ds.file_meta.TransferSyntaxUID)
                if not ds.file_meta.TransferSyntaxUID.is_compressed or "PixelData" not in ds:
                    continue
            except Exception:
                continue
            nf = int(getattr(ds, "NumberOfFrames", 1) or 1)
            shape = [
                str(ds.Columns),
                str(ds.Rows),
                str(ds.BitsStored),
                str(ds.SamplesPerPixel),
                str(ds.PhotometricInterpretation),
            ]
            if (
                (dcmtk
                and not ts.startswith("1.2.840.10008.1.2.4."))
                or (dcmtk
                and int(ts.rsplit(".", 1)[1]) not in range(50, 71))
            ):
                continue
            try:
                if dcmtk:
                    out = os.path.join(work, "dcmtk.dcm")
                    subprocess.run(["dcmdjpeg", path, out], check=True, capture_output=True)
                    ds_ref = pydicom.dcmread(out)
                    ref = ds_ref.pixel_array
                else:
                    ref = ds.pixel_array
            except Exception as e:
                summary["ref fails"] += 1
                print(f"REF-FAIL {f} {ts} {type(e).__name__}: {str(e)[:100]}")
                continue
            ref = ref.reshape(nf, -1) if nf > 1 else ref.reshape(1, -1)
            try:
                frames = list(generate_frames(ds.PixelData, number_of_frames=nf))
            except Exception as e:
                print(f"FRAMES-FAIL {f} {e}")
                continue
            worst, fail = 0, None
            for i, frame in enumerate(frames[:4]):
                fp, op = os.path.join(work, "f.bin"), os.path.join(work, "o.raw")
                open(fp, "wb").write(frame)
                r = subprocess.run([binary, ts, *shape, fp, op], capture_output=True, text=True)
                if r.returncode:
                    fail = (r.stderr.strip().splitlines() or ["?"])[-1][-160:]
                    break
                ours = np.frombuffer(open(op, "rb").read(), dtype="<u2").astype(np.int64)
                theirs = ref[i].astype(np.int64)
                if ds.PixelRepresentation == 1:
                    theirs = theirs & ((1 << int(ds.BitsStored)) - 1)
                if ours.size != theirs.size:
                    fail = f"size {ours.size} vs {theirs.size}"
                    break
                worst = max(worst, int(np.abs(ours - theirs).max()))
            pi = ds.PhotometricInterpretation
            tag = f"{f:44} {ts:24} {pi:13} {ds.BitsStored:2}b spp{ds.SamplesPerPixel} {nf}f"
            if fail:
                summary["ours fails"] += 1
                print(f"FAIL  {tag} {fail}")
            elif worst == 0:
                summary["identical"] += 1
                print(f"OK    {tag}")
            else:
                summary["differ"] += 1
                print(f"DIFF  {tag} max {worst}")
print(dict(summary))
