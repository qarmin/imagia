//! Minimized image box (`mini`, brand `mif3`): expanded into the items and properties a regular `meta` box would hold.
//! Layout follows ISO/IEC 23008-12 Amd 3 as implemented by libheif; gain maps, Exif and XMP are only skipped.

use super::{Colr, ConstructionMethod, Container, Extent, FourCc, Item, Property, PropertyRef, Reference};
use crate::{
    codecs::heif::error::{Error, Result},
    prelude::*,
};

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Bits<'a> {
    fn read(&mut self, n: usize) -> Result<u32> {
        let mut v = 0u64;
        for _ in 0..n {
            let byte = self
                .data
                .get(self.pos / 8)
                .ok_or(Error::Invalid("mini box too short"))?;
            v = v << 1 | u64::from((byte >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        u32::try_from(v).map_err(|_| Error::Invalid("mini field"))
    }

    fn flag(&mut self) -> Result<bool> {
        Ok(self.read(1)? != 0)
    }

    fn skip(&mut self, n: usize) -> Result<()> {
        self.pos = self.pos.checked_add(n).ok_or(Error::Invalid("mini box too short"))?;
        if self.pos > self.data.len() * 8 {
            return Err(Error::Invalid("mini box too short"));
        }
        Ok(())
    }

    fn align(&mut self) {
        self.pos = self.pos.div_ceil(8) * 8;
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let start = self.pos / 8;
        let end = start.checked_add(n).ok_or(Error::Invalid("mini box too short"))?;
        let s = self.data.get(start..end).ok_or(Error::Invalid("mini box too short"))?;
        self.pos = end * 8;
        Ok(s)
    }
}

/// Reads the HDR metadata blocks (`clli`, `mdcv`, `cclv`, `amve`, `reve`, `ndwt`) and returns `clli` when present.
fn hdr_blocks(b: &mut Bits<'_>) -> Result<Option<(u16, u16)>> {
    let flags = [b.flag()?, b.flag()?, b.flag()?, b.flag()?, b.flag()?, b.flag()?];
    let [clli, mdcv, cclv, amve, reve, ndwt] = flags;
    let light = if clli {
        let max_cll = u16::try_from(b.read(16)?).map_err(|_| Error::Invalid("clli"))?;
        let max_fall = u16::try_from(b.read(16)?).map_err(|_| Error::Invalid("clli"))?;
        Some((max_cll, max_fall))
    } else {
        None
    };
    if mdcv {
        b.skip(3 * 32 + 32 + 64)?;
    }
    if cclv {
        b.skip(2)?;
        let (primaries, min, max, avg) = (b.flag()?, b.flag()?, b.flag()?, b.flag()?);
        b.skip(2)?;
        b.skip(usize::from(primaries) * 6 * 32)?;
        b.skip((usize::from(min) + usize::from(max) + usize::from(avg)) * 32)?;
    }
    if amve {
        b.skip(64)?;
    }
    if reve {
        b.skip(128)?;
    }
    if ndwt {
        b.skip(32)?;
    }
    Ok(light)
}

/// Skips the gain map description and returns its `tmap_icc_flag`.
fn gainmap_header(b: &mut Bits<'_>, dim_bits: usize) -> Result<bool> {
    if !b.flag()? {
        b.skip(2 * dim_bits)?;
    }
    b.skip(8 + 1)?;
    let subsampling = b.read(2)?;
    if subsampling == 1 || subsampling == 2 {
        b.skip(1)?;
    }
    if subsampling == 1 {
        b.skip(1)?;
    }
    let float = b.flag()?;
    if float {
        b.skip(2)?;
    } else if b.flag()? {
        b.skip(3)?;
    }
    let tmap_icc = b.flag()?;
    if b.flag()? {
        b.skip(8 * 3 + 1)?;
    }
    Ok(tmap_icc)
}

fn item_type_for_brand(brand: FourCc) -> Result<FourCc> {
    match &brand {
        b"avif" => Ok(*b"av01"),
        b"heic" => Ok(*b"hvc1"),
        _ => Err(Error::Unsupported("mini box brand")),
    }
}

/// Orientation 1..=8 (EXIF numbering) as `irot` (90 degree steps counter-clockwise) and `imir` properties.
fn orientation_properties(orientation: u32) -> Vec<Property> {
    match orientation {
        2 => vec![Property::Imir(1)],
        3 => vec![Property::Irot(2)],
        4 => vec![Property::Imir(0)],
        5 => vec![Property::Irot(3), Property::Imir(1)],
        6 => vec![Property::Irot(3)],
        7 => vec![Property::Irot(3), Property::Imir(0)],
        8 => vec![Property::Irot(1)],
        _ => Vec::new(),
    }
}

pub(super) fn expand<'a>(c: &mut Container<'a>, body: &'a [u8], minor_brand: FourCc) -> Result<()> {
    let item_type = item_type_for_brand(minor_brand)?;
    let config_kind = if &item_type == b"av01" { *b"av1C" } else { *b"hvcC" };
    let mut b = Bits { data: body, pos: 0 };
    if b.read(2)? != 0 {
        return Err(Error::Unsupported("mini box version"));
    }
    let explicit_codec_types = b.flag()?;
    let float = b.flag()?;
    let full_range = b.flag()?;
    let alpha = b.flag()?;
    let explicit_cicp = b.flag()?;
    let hdr = b.flag()?;
    let icc = b.flag()?;
    let exif = b.flag()?;
    let xmp = b.flag()?;
    let subsampling = b.read(2)?;
    let orientation = b.read(3)? + 1;
    let dim_bits = if b.flag()? { 15 } else { 7 };
    let (width, height) = (b.read(dim_bits)? + 1, b.read(dim_bits)? + 1);
    if subsampling == 1 || subsampling == 2 {
        b.skip(1)?;
    }
    if subsampling == 1 {
        b.skip(1)?;
    }
    if float {
        return Err(Error::Unsupported("floating point mini image"));
    }
    let bit_depth = if b.flag()? { b.read(3)? + 9 } else { 8 };
    if alpha {
        b.skip(1)?;
    }
    let (primaries, transfer, matrix) = if explicit_cicp {
        (b.read(8)?, b.read(8)?, b.read(8)?)
    } else {
        (
            if icc { 2 } else { 1 },
            if icc { 2 } else { 13 },
            if subsampling == 0 { 2 } else { 6 },
        )
    };
    if explicit_codec_types {
        b.skip(64)?;
    }
    let (mut gainmap, mut tmap_icc, mut clli) = (false, false, None);
    if hdr {
        gainmap = b.flag()?;
        if gainmap {
            tmap_icc = gainmap_header(&mut b, dim_bits)?;
        }
        clli = hdr_blocks(&mut b)?;
        if gainmap {
            hdr_blocks(&mut b)?;
        }
    }
    let large_metadata = if icc || exif || xmp || gainmap {
        b.flag()?
    } else {
        false
    };
    let large_config = b.flag()?;
    let large_data = b.flag()?;
    let meta_bits = if large_metadata { 20 } else { 10 };
    let config_bits = if large_config { 12 } else { 3 };
    let data_bits = if large_data { 28 } else { 15 };

    let icc_size = if icc { b.read(meta_bits)? as usize + 1 } else { 0 };
    let tmap_icc_size = if gainmap && tmap_icc {
        b.read(meta_bits)? as usize + 1
    } else {
        0
    };
    let gainmap_metadata_size = if gainmap { b.read(meta_bits)? as usize } else { 0 };
    let gainmap_data_size = if gainmap { b.read(data_bits)? as usize } else { 0 };
    let gainmap_config_size = if gainmap && gainmap_data_size > 0 {
        b.read(config_bits)? as usize
    } else {
        0
    };
    let main_config_size = b.read(config_bits)? as usize;
    let main_data_size = b.read(data_bits)? as usize + 1;
    let alpha_data_size = if alpha { b.read(data_bits)? as usize } else { 0 };
    let alpha_config_size = if alpha && alpha_data_size > 0 {
        b.read(config_bits)? as usize
    } else {
        0
    };
    if exif || xmp {
        b.skip(1)?;
    }
    let exif_size = if exif { b.read(meta_bits)? as usize + 1 } else { 0 };
    let xmp_size = if xmp { b.read(meta_bits)? as usize + 1 } else { 0 };
    b.align();

    let main_config = b.take(main_config_size)?;
    let alpha_config = if alpha_data_size == 0 {
        &[][..]
    } else if alpha_config_size == 0 {
        main_config
    } else {
        b.take(alpha_config_size)?
    };
    b.take(gainmap_config_size)?;
    let icc_data = b.take(icc_size)?;
    b.take(tmap_icc_size)?;
    b.take(gainmap_metadata_size)?;
    let mut offset = b.pos / 8;
    let mut region = |size: usize| -> Result<Extent> {
        let extent = Extent {
            offset: offset as u64,
            length: size as u64,
        };
        offset = offset.checked_add(size).ok_or(Error::Invalid("mini box too short"))?;
        if offset > body.len() {
            return Err(Error::Invalid("mini item data outside of the box"));
        }
        Ok(extent)
    };
    let alpha_extent = region(alpha_data_size)?;
    region(gainmap_data_size)?;
    let main_extent = region(main_data_size)?;
    region(exif_size)?;
    region(xmp_size)?;

    c.primary_item = Some(1);
    c.idat = Some(body);
    let next_property = |c: &mut Container<'a>, p: Property, essential: bool| {
        c.properties.push(p);
        PropertyRef {
            index: u16::try_from(c.properties.len()).unwrap_or(u16::MAX),
            essential,
        }
    };
    let depth = u8::try_from(bit_depth).map_err(|_| Error::Invalid("mini bit depth"))?;
    let mut primary_props = Vec::new();
    if !main_config.is_empty() {
        let config = Property::CodecConfig {
            kind: config_kind,
            data: main_config.to_vec(),
        };
        primary_props.push(next_property(c, config, true));
    }
    let ispe = Property::Ispe { width, height };
    let ispe_ref = next_property(c, ispe, false);
    primary_props.push(ispe_ref);
    let pixi = Property::Pixi {
        bits_per_channel: vec![depth; 3],
    };
    primary_props.push(next_property(c, pixi, false));
    let to_u16 = |v: u32| u16::try_from(v).unwrap_or(2);
    let nclx = Property::Colr(Colr::Nclx {
        primaries: to_u16(primaries),
        transfer: to_u16(transfer),
        matrix: to_u16(matrix),
        full_range,
    });
    primary_props.push(next_property(c, nclx, true));
    if icc {
        primary_props.push(next_property(c, Property::Colr(Colr::Icc(icc_data.to_vec())), true));
    }
    if let Some((max_cll, max_fall)) = clli {
        primary_props.push(next_property(c, Property::Clli { max_cll, max_fall }, false));
    }
    for p in orientation_properties(orientation) {
        primary_props.push(next_property(c, p, true));
    }
    c.items.push(Item {
        id: 1,
        item_type,
        name: String::new(),
        hidden: false,
        construction: ConstructionMethod::Idat,
        extents: vec![main_extent],
        properties: primary_props,
    });

    if alpha_data_size > 0 {
        let mut alpha_props = Vec::new();
        if !alpha_config.is_empty() {
            let config = Property::CodecConfig {
                kind: config_kind,
                data: alpha_config.to_vec(),
            };
            alpha_props.push(next_property(c, config, true));
        }
        alpha_props.push(ispe_ref);
        let auxc = Property::AuxC {
            aux_type: "urn:mpeg:mpegB:cicp:systems:auxiliary:alpha".to_owned(),
        };
        alpha_props.push(next_property(c, auxc, true));
        c.items.push(Item {
            id: 2,
            item_type,
            name: String::new(),
            hidden: true,
            construction: ConstructionMethod::Idat,
            extents: vec![alpha_extent],
            properties: alpha_props,
        });
        c.references.push(Reference {
            kind: *b"auxl",
            from: 2,
            to_start: c.reference_targets.len(),
            to_len: 1,
        });
        c.reference_targets.push(1);
    }
    c.index = c.items.iter().enumerate().map(|(i, it)| (it.id, i)).collect();
    Ok(())
}
