use super::{BoxAt, Items, be, boxes, corrupt, find, is_icc, put, wrap};
use crate::{Result, prelude::*};

const ESSENTIAL: u64 = 1;

/// The `iprp` box (with header) without the ICC profile properties; the properties after a removed one move up, so the
/// associations of every `ipma` box are renumbered. `None` when the file has no ICC profile.
pub(super) fn iprp_without_icc(bytes: &[u8], p: &Items) -> Result<Option<Vec<u8>>> {
    let Some(iprp) = find(&p.children, *b"iprp") else {
        return Ok(None);
    };
    let inner = boxes(bytes, iprp.body())?;
    let Some(ipco) = find(&inner, *b"ipco") else {
        return Ok(None);
    };
    let props = boxes(bytes, ipco.body())?;
    let icc: Vec<usize> = props
        .iter()
        .enumerate()
        .filter(|(_, b)| is_icc(bytes, b))
        .map(|(i, _)| i + 1)
        .collect();
    if icc.is_empty() {
        return Ok(None);
    }
    let renumber = |index: usize| (!icc.contains(&index)).then(|| index - icc.iter().filter(|&&i| i < index).count());
    let mut body = Vec::new();
    for child in &inner {
        if child.start == ipco.start {
            let kept: Vec<u8> = props
                .iter()
                .enumerate()
                .filter(|(i, _)| !icc.contains(&(i + 1)))
                .flat_map(|(_, b)| bytes[b.start..b.end].iter().copied())
                .collect();
            body.extend_from_slice(&wrap(*b"ipco", &kept));
        } else if child.kind == *b"ipma" {
            let rebuilt = rebuild_ipma(bytes, child, &renumber).ok_or_else(|| corrupt("malformed ipma box"))?;
            body.extend_from_slice(&wrap(*b"ipma", &rebuilt));
        } else {
            body.extend_from_slice(&bytes[child.start..child.end]);
        }
    }
    Ok(Some(wrap(*b"iprp", &body)))
}

fn rebuild_ipma(bytes: &[u8], ipma: &BoxAt, renumber: &dyn Fn(usize) -> Option<usize>) -> Option<Vec<u8>> {
    let body = ipma.body();
    let version = *bytes.get(body.start)?;
    let wide = bytes.get(body.start + 3)? & 1 != 0;
    let count = be(bytes, body.start + 4, 4)?;
    let id_size = if version < 1 { 2 } else { 4 };
    let (size, index_mask) = if wide { (2, 0x7FFF) } else { (1, 0x7F) };
    let essential_bit = ESSENTIAL << (size * 8 - 1);
    let mut out = bytes.get(body.start..body.start + 8)?.to_vec();
    let mut at = body.start + 8;
    for _ in 0..count {
        out.extend_from_slice(bytes.get(at..at + id_size)?);
        at += id_size;
        let associations = *bytes.get(at)?;
        at += 1;
        let mut kept = Vec::new();
        for _ in 0..associations {
            let value = be(bytes, at, size)?;
            at += size;
            let index = usize::try_from(value & index_mask).ok()?;
            if let Some(new) = renumber(index) {
                kept.push((value & essential_bit) | new as u64);
            }
        }
        out.push(u8::try_from(kept.len()).ok()?);
        for value in kept {
            put(&mut out, value, size);
        }
    }
    Some(out)
}
