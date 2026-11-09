use crate::types::{IngestError, MAX_DSH_FRAME_BYTES};

pub fn scan_zstd_frame_end(buf: &[u8], offset: usize) -> Result<Option<usize>, IngestError> {
    if offset + 5 > buf.len() {
        return Ok(None);
    }
    let magic = u32::from_le_bytes([
        buf[offset],
        buf[offset + 1],
        buf[offset + 2],
        buf[offset + 3],
    ]);
    if magic != 0xFD2F_B528 {
        return Err(IngestError::ZstdInvalidFrame("bad_magic"));
    }
    let d = buf[offset + 4];
    if (d & 0x18) != 0 || (d & 0x03) != 0 {
        return Err(IngestError::ZstdUnsupportedFrame(
            "dictionary_or_reserved_bit",
        ));
    }
    let single = (d & 32) != 0;
    let flag = (d >> 6) & 3;
    let fcs_bytes = match flag {
        0 => {
            if single {
                1
            } else {
                0
            }
        }
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let mut p = offset + 5 + if single { 0 } else { 1 } + fcs_bytes;
    if p > buf.len() {
        return Ok(None);
    }
    loop {
        if p + 3 > buf.len() {
            return Ok(None);
        }
        let v = (buf[p] as usize) | ((buf[p + 1] as usize) << 8) | ((buf[p + 2] as usize) << 16);
        let last = (v & 1) != 0;
        let kind = (v >> 1) & 3;
        if kind == 3 {
            return Err(IngestError::ZstdInvalidBlock);
        }
        let block_len = if kind == 1 { 1 } else { v >> 3 };
        p = p.saturating_add(3).saturating_add(block_len);
        if p - offset > MAX_DSH_FRAME_BYTES {
            return Err(IngestError::ZstdFrameTooLarge);
        }
        if p > buf.len() {
            return Ok(None);
        }
        if last {
            break;
        }
    }
    if (d & 4) != 0 {
        p = p.saturating_add(4);
    }
    if p - offset > MAX_DSH_FRAME_BYTES {
        return Err(IngestError::ZstdFrameTooLarge);
    }
    if p <= buf.len() {
        Ok(Some(p))
    } else {
        Ok(None)
    }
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

pub fn decompress_zstd_frame(frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    if frame.len() > MAX_DSH_FRAME_BYTES {
        return Err(IngestError::ZstdFrameTooLarge);
    }
    let end = scan_zstd_frame_end(frame, 0)?.ok_or(IngestError::ZstdInvalidFrame("incomplete"))?;
    if end != frame.len() {
        return Err(IngestError::ZstdInvalidFrame("trailing_bytes"));
    }
    let d = frame[4];
    let single = (d & 32) != 0;
    let flag = (d >> 6) & 3;
    let fcs_bytes = match flag {
        0 => {
            if single {
                1
            } else {
                0
            }
        }
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let mut p = 5 + if single { 0 } else { 1 } + fcs_bytes;
    let mut out = Vec::new();
    let mut saw_compressed_block = false;
    loop {
        let v =
            (frame[p] as usize) | ((frame[p + 1] as usize) << 8) | ((frame[p + 2] as usize) << 16);
        let last = (v & 1) != 0;
        let kind = (v >> 1) & 3;
        let size = v >> 3;
        p += 3;
        match kind {
            0 => {
                if out.len().saturating_add(size) > MAX_DSH_FRAME_BYTES {
                    return Err(IngestError::ZstdFrameTooLarge);
                }
                out.extend_from_slice(&frame[p..p + size]);
                p += size;
            }
            1 => {
                if out.len().saturating_add(size) > MAX_DSH_FRAME_BYTES {
                    return Err(IngestError::ZstdFrameTooLarge);
                }
                let b = frame[p];
                out.resize(out.len() + size, b);
                p += 1;
            }
            2 => {
                saw_compressed_block = true;
                break;
            }
            _ => return Err(IngestError::ZstdInvalidBlock),
        }
        if last {
            break;
        }
    }
    if !saw_compressed_block {
        return Ok(out);
    }
    decompress_zstd_via_dylib(frame)
}

#[cfg(unix)]
fn decompress_zstd_via_dylib(frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    use std::ffi::{CStr, c_char, c_void};
    const RTLD_LAZY: i32 = 1;
    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    type ZstdDecompressFn = unsafe extern "C" fn(*mut c_void, usize, *const c_void, usize) -> usize;
    type ZstdIsErrorFn = unsafe extern "C" fn(usize) -> u32;

    const CANDIDATES: [&CStr; 4] = [
        c"/opt/homebrew/lib/libzstd.dylib",
        c"/opt/homebrew/lib/libzstd.1.dylib",
        c"/usr/local/lib/libzstd.dylib",
        c"libzstd.dylib",
    ];
    let mut handle: *mut c_void = std::ptr::null_mut();
    for path in CANDIDATES {
        let h = unsafe { dlopen(path.as_ptr(), RTLD_LAZY) };
        if !h.is_null() {
            handle = h;
            break;
        }
    }
    if handle.is_null() {
        return Err(IngestError::ZstdUnsupportedFrame("libzstd_unavailable"));
    }
    let decomp_ptr = unsafe { dlsym(handle, c"ZSTD_decompress".as_ptr()) };
    let is_err_ptr = unsafe { dlsym(handle, c"ZSTD_isError".as_ptr()) };
    if decomp_ptr.is_null() || is_err_ptr.is_null() {
        return Err(IngestError::ZstdUnsupportedFrame("zstd_symbols_missing"));
    }
    let zstd_decompress: ZstdDecompressFn = unsafe { std::mem::transmute(decomp_ptr) };
    let zstd_is_error: ZstdIsErrorFn = unsafe { std::mem::transmute(is_err_ptr) };

    let mut cap = (frame.len() * 8).clamp(64 * 1024, MAX_DSH_FRAME_BYTES);
    loop {
        let mut buf = vec![0u8; cap];
        let written = unsafe {
            zstd_decompress(
                buf.as_mut_ptr() as *mut c_void,
                buf.len(),
                frame.as_ptr() as *const c_void,
                frame.len(),
            )
        };
        if unsafe { zstd_is_error(written) } == 0 {
            buf.truncate(written);
            return Ok(buf);
        }
        if cap >= MAX_DSH_FRAME_BYTES {
            return Err(IngestError::ZstdInvalidFrame("decompress_failed"));
        }
        cap = (cap * 4).min(MAX_DSH_FRAME_BYTES);
    }
}

#[cfg(not(unix))]
fn decompress_zstd_via_dylib(_frame: &[u8]) -> Result<Vec<u8>, IngestError> {
    Err(IngestError::ZstdUnsupportedFrame("libzstd_unavailable"))
}
