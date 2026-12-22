use crate::types::{IngestError, MAX_DSH_FRAME_BYTES};
use std::io::Read;

pub(crate) fn parse_zstd_frame_header(hdr5: &[u8]) -> Result<(usize, bool), IngestError> {
    let magic = u32::from_le_bytes([hdr5[0], hdr5[1], hdr5[2], hdr5[3]]);
    if magic != 0xFD2F_B528 { return Err(IngestError::ZstdInvalidFrame("bad_magic")); }
    let d = hdr5[4];
    if (d & 0x18) != 0 || (d & 0x03) != 0 {
        return Err(IngestError::ZstdUnsupportedFrame("dictionary_or_reserved_bit"));
    }
    let single = (d & 32) != 0;
    let fcs_bytes = match (d >> 6) & 3 {
        0 => usize::from(single),
        1 => 2,
        2 => 4,
        _ => 8,
    };
    Ok((5 + usize::from(!single) + fcs_bytes, (d & 4) != 0))
}

pub(crate) fn parse_zstd_block_header(bh: [u8; 3]) -> Result<(bool, usize), IngestError> {
    let v = (bh[0] as usize) | ((bh[1] as usize) << 8) | ((bh[2] as usize) << 16);
    let kind = (v >> 1) & 3;
    if kind == 3 { return Err(IngestError::ZstdInvalidBlock); }
    Ok(((v & 1) != 0, if kind == 1 { 1 } else { v >> 3 }))
}

pub fn scan_zstd_frame_end(buf: &[u8], offset: usize) -> Result<Option<usize>, IngestError> {
    if buf.len().saturating_sub(offset) < 5 { return Ok(None); }
    let (hdr_len, has_checksum) = parse_zstd_frame_header(&buf[offset..offset + 5])?;
    let mut p = offset.checked_add(hdr_len).ok_or(IngestError::ZstdFrameTooLarge)?;
    if p > buf.len() { return Ok(None); }
    loop {
        if buf.len().saturating_sub(p) < 3 { return Ok(None); }
        let (last, block_len) = parse_zstd_block_header([buf[p], buf[p + 1], buf[p + 2]])?;
        p = p.checked_add(3).and_then(|v| v.checked_add(block_len)).ok_or(IngestError::ZstdFrameTooLarge)?;
        if p - offset > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
        if p > buf.len() { return Ok(None); }
        if last { break; }
    }
    if has_checksum { p = p.checked_add(4).ok_or(IngestError::ZstdFrameTooLarge)?; }
    if p - offset > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
    Ok((p <= buf.len()).then_some(p))
}

pub fn encode_zstd_raw_frame(payload: &[u8], with_checksum: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 16);
    out.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
    let d: u8 = if with_checksum { 0x20 | 0x04 } else { 0x20 };
    let flag: u8 = if payload.len() <= 255 {
        0
    } else if payload.len() <= 65535 + 256 {
        1 << 6
    } else {
        2 << 6
    };
    out.push(d | flag);
    match flag >> 6 {
        0 => out.push(payload.len() as u8),
        1 => {
            let val = (payload.len() - 256) as u16;
            out.extend_from_slice(&val.to_le_bytes());
        }
        _ => {
            let val = payload.len() as u32;
            out.extend_from_slice(&val.to_le_bytes());
        }
    }
    if payload.is_empty() {
        out.extend_from_slice(&[1, 0, 0]);
    } else {
        let mut offset = 0;
        while offset < payload.len() {
            let chunk_len = (payload.len() - offset).min(128 * 1024);
            let is_last = offset + chunk_len == payload.len();
            let header: u32 = ((chunk_len as u32) << 3) | if is_last { 1 } else { 0 };
            out.push((header & 0xff) as u8);
            out.push(((header >> 8) & 0xff) as u8);
            out.push(((header >> 16) & 0xff) as u8);
            out.extend_from_slice(&payload[offset..offset + chunk_len]);
            offset += chunk_len;
        }
    }
    if with_checksum {
        out.extend_from_slice(&[0, 0, 0, 0]);
    }
    out
}

pub fn encode_zstd_rle_frame(byte: u8, repeat: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(16);
    out.extend_from_slice(&0xFD2F_B528u32.to_le_bytes());
    out.push(0x20 | (2 << 6));
    out.extend_from_slice(&(repeat as u32).to_le_bytes());
    let header: u32 = ((repeat as u32) << 3) | (1 << 1) | 1;
    out.push((header & 0xff) as u8);
    out.push(((header >> 8) & 0xff) as u8);
    out.push(((header >> 16) & 0xff) as u8);
    out.push(byte);
    out
}

pub fn decompress_zstd_frame_with<F>(frame: &[u8], compressed_fallback: F) -> Result<Vec<u8>, IngestError>
where F: FnOnce(&[u8]) -> Result<Vec<u8>, IngestError> {
    if frame.len() > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
    let end = scan_zstd_frame_end(frame, 0)?.ok_or(IngestError::ZstdInvalidFrame("incomplete"))?;
    if end != frame.len() { return Err(IngestError::ZstdInvalidFrame("trailing_bytes")); }
    let (mut p, _) = parse_zstd_frame_header(&frame[..5])?;
    let (mut out, mut saw_compressed_block) = (Vec::new(), false);
    loop {
        let v = (frame[p] as usize) | ((frame[p + 1] as usize) << 8) | ((frame[p + 2] as usize) << 16);
        let (last, kind, size) = ((v & 1) != 0, (v >> 1) & 3, v >> 3);
        p += 3;
        match kind {
            0 => {
                if out.len().saturating_add(size) > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
                out.extend_from_slice(&frame[p..p + size]); p += size;
            }
            1 => {
                if out.len().saturating_add(size) > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
                out.resize(out.len() + size, frame[p]); p += 1;
            }
            2 => { saw_compressed_block = true; break; }
            _ => return Err(IngestError::ZstdInvalidBlock),
        }
        if last { break; }
    }
    if !saw_compressed_block { Ok(out) } else { compressed_fallback(frame) }
}

pub fn decompress_zstd_compressed_frame(frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    if frame.len() > MAX_DSH_FRAME_BYTES {
        return Err(IngestError::ZstdFrameTooLarge);
    }
    let mut decoder = zstd::stream::read::Decoder::with_buffer(frame)
        .map_err(|_| IngestError::ZstdInvalidFrame("zstd_decompress_failed"))?
        .single_frame();
    let mut out = Vec::new();
    let limit = (MAX_DSH_FRAME_BYTES as u64) + 1;
    (&mut decoder)
        .take(limit)
        .read_to_end(&mut out)
        .map_err(|_| IngestError::ZstdInvalidFrame("zstd_decompress_failed"))?;
    if out.len() > MAX_DSH_FRAME_BYTES {
        return Err(IngestError::ZstdFrameTooLarge);
    }
    Ok(out)
}

pub fn decompress_zstd_frame(frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    decompress_zstd_frame_with(frame, decompress_zstd_compressed_frame)
}
