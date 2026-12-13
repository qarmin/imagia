# Raw samples the own decoder does not decode yet

The 39 files of the raw.pixls.us survey (458 samples, `just verify-raw-parallel`) that `imagia::raw` reports as unsupported, plus one that LibRaw cannot read, so work on them can start without a new survey. All are CC0 from https://raw.pixls.us/ and never committed.

Download them into `tmp/raw_samples/<ext>/` (same names as the crawl) and check them against LibRaw:

```sh
python3 -I scripts/fetch_raw_samples.py --url $(sed -n 's/^- https/https/p' docs/results/RAW_UNSUPPORTED_SAMPLES.md)
scripts/build_raw_tools.sh && cargo build --release --features raw --example raw_inspect && cargo build --release --manifest-path verify/Cargo.toml --example rawler_dump
python3 -I scripts/verify_raw_libraw.py tmp/raw_samples/orf/<file>
```

## Olympus compressed ORF (16)

All start the stream with a 39-zero-bit marker (US7259698B2); the codec itself is not specified anywhere we may read, see `docs/FORMATS.md` and `docs/TODO.md`.

- https://raw.pixls.us/data/OLYMPUS/E-M5%20Mark%20III/PB290154.ORF
- https://raw.pixls.us/data/OLYMPUS/STYLUS1,1s/P4155261.ORF
- https://raw.pixls.us/data/OM%20Digital%20Solutions/OM-3/P5048182.ORF
- https://raw.pixls.us/data/OM%20Digital%20Solutions/OM-5MarkII/OM_System_OM-5_2_regular.ORF
- https://raw.pixls.us/data/OM%20System/OM-1/OM_Systems_OM1_RAW_Image_20mpx_P1010025.ORF
- https://raw.pixls.us/data/Olympus/E-3/E_3__3099164_casco_antiguo_petrer.ORF
- https://raw.pixls.us/data/Olympus/E-30/RAW_OLYMPUS_E30.ORF
- https://raw.pixls.us/data/Olympus/E-410/PC309398.ORF
- https://raw.pixls.us/data/Olympus/E-420/P4232993.ORF
- https://raw.pixls.us/data/Olympus/E-450/20220605_0011.ORF
- https://raw.pixls.us/data/Olympus/E-5/_7061961_copy.ORF
- https://raw.pixls.us/data/Olympus/E-510/Olympus_E510-4.ORF
- https://raw.pixls.us/data/Olympus/E-520/RAW_OLYMPUS_E520.ORF
- https://raw.pixls.us/data/Olympus/E-600/RAW_OLYMPUS_E600.ORF
- https://raw.pixls.us/data/Olympus/E-620/_1100778.orf
- https://raw.pixls.us/data/Olympus/E-M1/sc000877.orf

## Fujifilm compressed RAF (14)

The header layout known so far is in `docs/results/VERIFICATION.md`.

- https://raw.pixls.us/data/FUJIFILM/X-E5/DSCF0204.RAF
- https://raw.pixls.us/data/FUJIFILM/X-M5/DSCF0622_-_compressed.RAF
- https://raw.pixls.us/data/FUJIFILM/X-T30%20III/DSCF0133.RAF
- https://raw.pixls.us/data/FUJIFILM/X-T50/DSCF0120.RAF
- https://raw.pixls.us/data/Fujifilm/X-E3/DSCF2176.RAF
- https://raw.pixls.us/data/Fujifilm/X-E4/fuji_xe4_32_lossy.RAF
- https://raw.pixls.us/data/Fujifilm/X-H2S/IMG-20221005-0667.raf
- https://raw.pixls.us/data/Fujifilm/X-Pro2/_DSF3051.RAF
- https://raw.pixls.us/data/Fujifilm/X-S10/Fujifilm-X-S10-compressed.RAF
- https://raw.pixls.us/data/Fujifilm/X-S20/DSCF2529.RAF
- https://raw.pixls.us/data/Fujifilm/X-T2/20170114_174341_TFW04727.RAF
- https://raw.pixls.us/data/Fujifilm/X-T20/DSCF0527.RAF
- https://raw.pixls.us/data/Fujifilm/X-T30%20II/compressed_X-T30II.RAF
- https://raw.pixls.us/data/Fujifilm/X100F/DSCF5760_x100f_lossless_compressed_raw_Temple.RAF

## Fujifilm SuperCCD SR, two photodiodes per site (1)

- https://raw.pixls.us/data/Fujifilm/FinePix%20F700/RAW_FUJI_F700.RAF

## Fujifilm HS10, no colour pattern record (1)

- https://raw.pixls.us/data/Fujifilm/FinePix%20HS10%20HS11/RAW_FUJI_FINEPIX_HS10.RAF

## Kodak KDC without strip lists (2)

- https://raw.pixls.us/data/Kodak/DC120/RAW_KODAK_DC120_WITH_JPEG.KDC
- https://raw.pixls.us/data/Kodak/DC50/RAW_KODAK_DC50.KDC

## Nikon small NEF, YCbCr (2)

- https://raw.pixls.us/data/Nikon/D4S/FU9_3802.NEF
- https://raw.pixls.us/data/Nikon/D810/DSC_1888.NEF

## Nikon D1X, compressed NEF without a linearization tag (1)

Earlier attempt described in `docs/results/VERIFICATION.md`.

- https://raw.pixls.us/data/Nikon/D1X/D1x_20040730_ub20_035.NEF

## Samsung compressed SRW 32770 (1)

Row offset table notes in `docs/results/VERIFICATION.md`.

- https://raw.pixls.us/data/Samsung/EK-GN120/20231015_094741.srw

## Samsung compressed SRW 32773 (1)

- https://raw.pixls.us/data/Samsung/NX1/2016-07-23-142101_sam_9364.srw

## LibRaw cannot read it (1)

Not compared against LibRaw ("Unsupported file format"); compare with `rawler_dump` instead.

- https://raw.pixls.us/data/Sony/ILCE-7M4/ILCE-7M4_DSC06675_FullFrame-LossLess-Compressed-Medium.ARW
