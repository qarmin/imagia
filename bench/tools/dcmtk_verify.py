"""Cross-check of the dumped streams (`imagia dump`) against DCMTK.

1. Every JPEG Lossless / JPEG-LS / RLE stream is wrapped in a DICOM file and decoded by DCMTK
   (dcmdjpeg / dcmdjpls / dcmdrle); the pixels must equal the native ones.
2. The native image is encoded by DCMTK (dcmcjpeg SV1..7, dcmcjpls three interleave modes, dcmcrle) and
   its fragment compared with ours: the entropy-coded data for JPEG, the whole stream for JPEG-LS and RLE.

Usage: uv run --no-project --with pydicom==3.0.1 python -I tools/dcmtk_verify.py <dump dir> <work dir>
"""

import re
import subprocess
import sys
from pathlib import Path

from pydicom.dataset import Dataset, FileMetaDataset
from pydicom.encaps import encapsulate, generate_frames
from pydicom.filereader import dcmread
from pydicom.uid import ExplicitVRLittleEndian, generate_uid

SC = "1.2.840.10008.5.1.4.1.1.7"
TS_SV1 = "1.2.840.10008.1.2.4.70"
TS_P14 = "1.2.840.10008.1.2.4.57"
TS_LS = "1.2.840.10008.1.2.4.80"
TS_RLE = "1.2.840.10008.1.2.5"


def transfer_syntax(encoder: str) -> str | None:
    if m := re.match(r"(imagia|libjpeg-turbo)_sv(\d)$", encoder):
        return TS_SV1 if m.group(2) == "1" else TS_P14
    if encoder.startswith(("imagia_jpeg-ls", "codecsls", "dcmnorm-jpegls", "charls")):
        return TS_LS
    if encoder in ("imagia_rle", "rle-rust"):
        return TS_RLE
    return None


def dataset(width: int, height: int, bits: int, comps: int, ts: str, pixel_data: bytes) -> Dataset:
    meta = FileMetaDataset()
    meta.MediaStorageSOPClassUID = SC
    meta.MediaStorageSOPInstanceUID = generate_uid()
    meta.TransferSyntaxUID = ts
    ds = Dataset()
    ds.file_meta = meta
    ds.SOPClassUID = SC
    ds.SOPInstanceUID = meta.MediaStorageSOPInstanceUID
    ds.StudyInstanceUID = generate_uid()
    ds.SeriesInstanceUID = generate_uid()
    ds.Modality = "OT"
    ds.PatientName = "Bench^Test"
    ds.PatientID = "BENCH"
    ds.Rows = height
    ds.Columns = width
    ds.SamplesPerPixel = comps
    ds.PhotometricInterpretation = "MONOCHROME2" if comps == 1 else "RGB"
    if comps == 3:
        ds.PlanarConfiguration = 0
    ds.BitsAllocated = 8 if bits <= 8 else 16
    ds.BitsStored = bits
    ds.HighBit = bits - 1
    ds.PixelRepresentation = 0
    if ts == ExplicitVRLittleEndian:
        ds.PixelData = pixel_data
        ds["PixelData"].VR = "OB" if bits <= 8 else "OW"
    else:
        ds.PixelData = encapsulate([pixel_data])
        ds["PixelData"].VR = "OB"
        ds["PixelData"].is_undefined_length = True
    return ds


def run(*args: str) -> None:
    subprocess.run(args, check=True, capture_output=True)


def fragments(path: Path) -> bytes:
    ds = dcmread(path)
    return next(generate_frames(ds.PixelData, number_of_frames=1))


def jpeg_scan(stream: bytes) -> bytes:
    at = stream.find(b"\xff\xda")
    length = int.from_bytes(stream[at + 2 : at + 4], "big")
    return stream[at + 2 + length :]


def strip_pad(stream: bytes) -> bytes:
    """DCMTK makes a fragment even with a fill byte FF before EOI (allowed by T.81 and T.87)."""
    if stream.endswith(b"\xff\xff\xd9"):
        return stream[:-3] + b"\xff\xd9"
    return stream


def main() -> int:
    dump, work = Path(sys.argv[1]), Path(sys.argv[2])
    work.mkdir(parents=True, exist_ok=True)
    decode_ok = decode_bad = 0
    same: dict[str, list[str]] = {}
    for native in sorted(dump.glob("*.native")):
        base = native.stem
        w, h, b, c = re.match(r"\d+_(\d+)x(\d+)_(\d+)b_(\d+)c", base).groups()
        w, h, b, c = int(w), int(h), int(b), int(c)
        raw = native.read_bytes()
        native_dcm = work / f"{base}.native.dcm"
        dataset(w, h, b, c, ExplicitVRLittleEndian, raw).save_as(native_dcm, enforce_file_format=True)

        ours: dict[str, bytes] = {}
        for stream in sorted(dump.glob(f"{base}__*.bin")):
            encoder = stream.stem.split("__", 1)[1]
            ts = transfer_syntax(encoder)
            if ts is None:
                continue
            data = stream.read_bytes()
            ours[encoder] = data
            enc_dcm = work / f"{base}__{encoder}.dcm"
            out_dcm = work / f"{base}__{encoder}.dec.dcm"
            dataset(w, h, b, c, ts, data + (b"\x00" if len(data) % 2 else b"")).save_as(
                enc_dcm, enforce_file_format=True
            )
            tool = {TS_SV1: "dcmdjpeg", TS_P14: "dcmdjpeg", TS_LS: "dcmdjpls", TS_RLE: "dcmdrle"}[ts]
            try:
                run(tool, str(enc_dcm), str(out_dcm))
                decoded = dcmread(out_dcm).PixelData
                if decoded[: len(raw)] == raw:
                    decode_ok += 1
                else:
                    decode_bad += 1
                    print(f"MISMATCH {tool} {base} {encoder}")
            except subprocess.CalledProcessError as e:
                decode_bad += 1
                print(f"ERROR {tool} {base} {encoder}: {e.stderr.decode()[:200]}")

        dcmtk_encodings = [("dcmcjpeg +e1", ["dcmcjpeg", "+e1"], "jpeg")]
        dcmtk_encodings += [
            (f"dcmcjpeg +el +sv {sv}", ["dcmcjpeg", "+el", "+sv", str(sv)], "jpeg") for sv in range(1, 8)
        ]
        dcmtk_encodings += [(f"dcmcjpls {m}", ["dcmcjpls", m], "ls") for m in ("+il", "+is", "+in")]
        dcmtk_encodings += [("dcmcrle", ["dcmcrle"], "rle")]
        for label, cmd, kind in dcmtk_encodings:
            out = work / f"{base}__dcmtk.dcm"
            try:
                run(*cmd, str(native_dcm), str(out))
            except subprocess.CalledProcessError as e:
                print(f"ERROR {label} {base}: {e.stderr.decode()[:200]}")
                continue
            theirs = fragments(out)
            matches = []
            for encoder, data in ours.items():
                if kind == "jpeg" and transfer_syntax(encoder) in (TS_SV1, TS_P14):
                    if jpeg_scan(strip_pad(theirs)) == jpeg_scan(data):
                        matches.append(encoder)
                elif kind == "ls" and transfer_syntax(encoder) == TS_LS:
                    if strip_pad(theirs) == data:
                        matches.append(encoder)
                elif kind == "rle" and transfer_syntax(encoder) == TS_RLE:
                    if theirs == data:
                        matches.append(encoder)
            same.setdefault(label, []).append(f"{base}: {', '.join(matches) or '-'}")

    print(f"\nDCMTK decoded our streams: {decode_ok} ok, {decode_bad} wrong")
    print("\nOur encoders producing DCMTK's bytes (JPEG: entropy-coded data):")
    for label, rows in same.items():
        print(f"  {label}")
        for row in rows:
            print(f"    {row}")
    return 1 if decode_bad else 0


if __name__ == "__main__":
    sys.exit(main())
