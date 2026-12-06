# Standards and specifications

Documents to check when imgalifier and a reference decoder disagree (the open items in `TODO.md`, the differences listed in `OTHER_IMPLEMENTATIONS.md`). The URLs come from a web search and were not all opened; none of the standards below is vendored, only the ones in the local `references/` directory exist on the maintainer's machine. Where a standard is paywalled the link points to the free preview, draft or sample.

### In the local `references/` directory (git-ignored, never distributed)

- `references/av1-avif/` (AVIF v1.0.0, v1.1.0, v1.2.0 as HTML and `index.bs`): alpha as an auxiliary image item, `prem`, `clap` and `irot` constraints, grids. Governs the AVIF items (shared alpha item, grid tile alpha).
- `references/av1-spec/` (AV1 bitstream and decoding process, `docs/av1-spec.pdf`): the AV1 decoder (`vendor/rav1d`) and the colour conversion inputs.
- `references/libheif/` and `references/libde265/` (source): de facto reference for HEIF and HEVC behaviour where the standard is silent (which image is the primary one, how `clap` on odd 4:2:0 sizes is rounded, premultiplied alpha left as stored). `scripts/build_heif_reference.sh` builds both into `tmp/tools/prefix`. Source code is evidence of what libheif does, not of what is correct.
- `references/dav1d/`, `references/rav1d/`, `references/zune-image/`, `references/avif-parse/`, `references/imazen-heic/` (implementations; `imazen-heic/spec.md` is a design note about HEVC backends, not a standard).

### HEIF, HEIC, AVIF (primary item, `clap`/`irot`/`imir`, `prem`, grids, auxiliary alpha)

- ISO/IEC 23008-12 (HEIF): clauses 6.5.9 `clap`, 6.5.10 `irot`, 6.5.12 `imir`; transformative properties apply in the order of their association; the primary item, thumbnails (`thmb`), grids, `prem` and auxiliary images (`auxl`). Paywalled; copies found: https://archive.org/download/iso-23008-12/ISO%2023008-12.pdf and the FDIS 2022 sample https://cdn.standards.iteh.ai/samples/83650/6aa7ed236ab54df892ba6846e0f371d0/ISO-IEC-FDIS-23008-12.pdf.
- ISO/IEC 23000-22 (MIAF): MIAF master, thumbnail and auxiliary image items, the primary item (7.3.2) and alpha plane constraints. Previews: https://cdn.standards.iteh.ai/samples/87576/a312fa7f67b64db8b9950c7a6b1b2c22/ISO-IEC-23000-22-2025.pdf (2nd edition) and https://cdn.standards.iteh.ai/samples/74417/e4b2ab8fde514bb9a1fe0543d17e24c2/ISO-IEC-23000-22-2019.pdf.
- ISO/IEC 14496-12 (ISOBMFF, boxes, `pitm`, `iref`, `ipma`, `clap`): free 2015 edition and Amendment 2:2018 (image file format) at https://standards.iso.org/ittf/PubliclyAvailableStandards/c068960_ISO_IEC_14496-12_2015.zip and https://standards.iso.org/ittf/PubliclyAvailableStandards/c071851_ISO_IEC_14496-12_2015_Amd_2_2018.zip; 2022 sample https://cdn.standards.iteh.ai/samples/83102/10d2d2a2f2e941c2bc3b8cd2e68ddd58/ISO-IEC-14496-12-2022.pdf.
- AVIF v1.2.0: https://aomediacodec.github.io/av1-avif/v1.2.0.html (PDF https://aomedia.org/docs/AV1%20Image%20File%20Format%20(AVIF)%20v1.2.0.pdf); the `clap` origin constraint is in 2.2.3.
- ITU-T H.265 (HEVC, free): https://www.itu.int/rec/T-REC-H.265-202601-I/en (older editions on the same site).
- Nokia HEIF conformance files and their descriptions (`conformance_file_descriptions.xlsx`, the C0xx files such as C005 whose `pitm` is a thumbnail): https://github.com/nokiatech/heif_conformance; mirror https://download.tsi.telecom-paristech.fr/gpac/MPEG/ISOBMFF-Conformance/heif/. HEIF overview: https://nokiatech.github.io/heif/technical.html.
- Other implementations that took a position on a thumbnail as the primary item: https://github.com/webmproject/CrabbyAvif/pull/994 (decodes a primary item that is also a thumbnail, enables C005).

### JPEG 2000 (subsampled components, CMYK)

- ITU-T T.800 (ISO/IEC 15444-1, free): SIZ marker XRsiz/YRsiz (A.5.1), reference grid and chrominance sub-sampling (G.4): https://www.itu.int/rec/dologin_pub.asp?lang=e&id=T-REC-T.800-200208-S!!PDF-E&type=items; contents of the 2024 edition https://www.itu.int/dms_pubrec/itu-t/rec/t/T-REC-T.800-202407-I!!TOC-HTM-E.htm. Part 1 JP2 defines only sRGB, grey and sYCC.
- ITU-T T.801 (ISO/IEC 15444-2, JPX): enumerated colourspaces (CMYK 55, YCCK 53, CMY 54): https://www.itu.int/epublications/ru/publication/itu-t-t-801-v3-2023-08-information-technology-jpeg-2000-image-coding-system-extensions/en. A JP2 with four components and a CMYK colour specification is outside what T.800 alone defines.
- Committee draft of 15444-1 for reading: https://www.eecis.udel.edu/~amer/CISC651/JPEG2000_draft_std_cd15444-1.pdf.

### WebP (animation frame composition)

- RFC 9649 (WebP image format): `ANMF` frames, blending and disposal (2.7.1.1), canvas, background colour, alpha-blending formula: https://datatracker.ietf.org/doc/html/rfc9649 and https://www.rfc-editor.org/rfc/rfc9649.pdf.

### TIFF (floating point, predictors, CMYK)

- TIFF 6.0: https://www.itu.int/itudoc/itu-t/com16/tiff-fx/docs/tiff6.pdf (also https://alternatiff.com/resources/TIFF6.pdf); section 14 is the differencing predictor (Predictor 2), photometric interpretations including separated (CMYK).
- Adobe Photoshop TIFF Technical Note 3 (floating point predictor, Predictor 3, 2005): http://chriscox.org/TIFFTN3d1.pdf; Photoshop TIFF technical notes https://alternatiff.com/resources/TIFFphotoshop.pdf. libtiff `tif_predict.c` is a working implementation of Predictor 3; https://github.com/image-rs/image-tiff/issues/89 discusses it.
- libtiff documentation index: http://www.libtiff.org/document.html.

### EXR (premultiplied alpha, data and display window)

- OpenEXR technical introduction (premultiplied colour by convention, zero alpha with non-zero colour is legal, display and data windows): https://openexr.com/en/latest/TechnicalIntroduction.html and file layout https://openexr.com/en/latest/OpenEXRFileLayout.html.

### Other formats the survey compared

- ITU-T T.81 (JPEG, free): https://www.w3.org/Graphics/JPEG/itu-t81.pdf; T.84 (JPEG extensions): https://www.itu.int/rec/T-REC-T.84-199607-I/en; T.87 (JPEG-LS, free, with a conformance image set): https://www.itu.int/rec/T-REC-T.87-199806-I.
- PNG Third Edition (W3C): https://www.w3.org/TR/png-3/ (tRNS with palettes, bit depths 1-16, Adam7); PNG 1.0 as RFC 2083: https://datatracker.ietf.org/doc/html/rfc2083.
- JPEG XL ISO/IEC 18181-1: committee draft https://arxiv.org/pdf/1908.03565, 2nd edition sample https://cdn.standards.iteh.ai/samples/85066/82cf93f5519e4d5b8ff2a9e06f69d97e/ISO-IEC-18181-1-2024.pdf; overview paper https://arxiv.org/html/2506.05987v2. The reference implementation is libjxl.
- Truevision TGA 2.0 (attribute bits in the image descriptor, extension area byte 494 for the alpha type; an image whose attribute bits say 1 but whose data bit is 0 is ambiguous without it): https://archive.org/details/tgaffs and https://www.ludorg.net/amnesia/TGA_File_Format_Spec.html.
- GIF89a: https://www.w3.org/Graphics/GIF/spec-gif89a.txt (canvas versus frame rectangle, disposal).
- BMP bitfield masks and alpha: no standard of record; the `bmpsuite` expectations (`references/zune-image/test-images/bmp/`) say which of several readings is acceptable.
