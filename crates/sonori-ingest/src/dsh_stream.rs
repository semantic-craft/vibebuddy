mod feed;

pub use feed::DshSessionFeed;
pub(crate) use feed::extract_dsh_transcript_turn_digest;
use feed::DshFileState;
use crate::types::{IngestError, MAX_DSH_FRAME_BYTES};
use crate::zstd::{decompress_zstd_frame_with, parse_zstd_block_header, parse_zstd_frame_header};
use sonori_contract::IngestEvent;
use std::io::{ErrorKind, Read, Seek, SeekFrom};

fn io_err<T>(_: T) -> IngestError { IngestError::ZstdInvalidFrame("io_error") }
fn read_exact_or_eof<R: Read>(reader: &mut R, buf: &mut [u8]) -> Result<bool, IngestError> {
    match reader.read_exact(buf) { Ok(()) => Ok(true), Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(false), Err(e) => Err(io_err(e)) }
}
pub fn scan_zstd_frame_end_from_reader<R: Read + Seek>(reader: &mut R, start_offset: u64, file_len: u64) -> Result<Option<u64>, IngestError> {
    if file_len.saturating_sub(start_offset) < 5 { return Ok(None); }
    reader.seek(SeekFrom::Start(start_offset)).map_err(io_err)?;
    let mut hdr = [0u8; 5];
    if !read_exact_or_eof(reader, &mut hdr)? { return Ok(None); }
    let (hdr_len, has_checksum) = parse_zstd_frame_header(&hdr)?;
    let mut p = start_offset.checked_add(hdr_len as u64).ok_or(IngestError::ZstdFrameTooLarge)?;
    if p > file_len { return Ok(None); }
    loop {
        if file_len.saturating_sub(p) < 3 { return Ok(None); }
        reader.seek(SeekFrom::Start(p)).map_err(io_err)?;
        let mut bh = [0u8; 3];
        if !read_exact_or_eof(reader, &mut bh)? { return Ok(None); }
        let (last, block_len) = parse_zstd_block_header(bh)?;
        p = p.checked_add(3).and_then(|v| v.checked_add(block_len as u64)).ok_or(IngestError::ZstdFrameTooLarge)?;
        if p - start_offset > MAX_DSH_FRAME_BYTES as u64 { return Err(IngestError::ZstdFrameTooLarge); }
        if p > file_len { return Ok(None); }
        if last { break; }
    }
    if has_checksum { p = p.checked_add(4).ok_or(IngestError::ZstdFrameTooLarge)?; }
    if p - start_offset > MAX_DSH_FRAME_BYTES as u64 { return Err(IngestError::ZstdFrameTooLarge); }
    Ok((p <= file_len).then_some(p))
}
impl DshSessionFeed {
    fn clear_active_turns_for_file(&mut self, file_key: &str) {
        if let Some(sid) = self.files.get(file_key).and_then(|st| st.session_id.as_ref()) { self.active_turns.retain(|(id, _)| id != sid); }
    }
    pub fn record_baseline_with_id(&mut self, file_key: &str, baseline_offset: usize, file_id: Option<(u64, u64)>) -> Result<(), IngestError> {
        if self.files.len() >= 8192 && !self.files.contains_key(file_key) { return Err(IngestError::DshTooManySessions); }
        self.clear_active_turns_for_file(file_key);
        self.files.insert(file_key.to_string(), DshFileState { baseline_offset, file_id, ..Default::default() }); Ok(())
    }
    pub fn reset_file_state(&mut self, file_key: &str, baseline_offset: usize, file_id: Option<(u64, u64)>) {
        self.clear_active_turns_for_file(file_key);
        if let Some(st) = self.files.get_mut(file_key) { *st = DshFileState { baseline_offset, file_id, ..Default::default() }; }
    }
    pub fn remove_file_state(&mut self, file_key: &str) { self.clear_active_turns_for_file(file_key); self.files.remove(file_key); }
    pub fn sync_file_id(&mut self, file_key: &str, file_id: (u64, u64)) -> bool {
        if self.files.get(file_key).is_some_and(|st| st.file_id.is_some_and(|prev| prev != file_id)) { self.reset_file_state(file_key, 0, Some(file_id)); return true; }
        if let Some(st) = self.files.get_mut(file_key) { st.file_id = Some(file_id); }
        false
    }
    pub fn file_offset(&self, file_key: &str) -> Option<usize> { self.files.get(file_key).map(|st| st.offset) }
    pub fn ingest_zstd_reader_into<R: Read + Seek, F>(
        &mut self, file_key: &str, file_id: Option<(u64, u64)>, reader: &mut R,
        received_at_secs: i64, emitted: &mut Vec<IngestEvent>, mut decompress: F,
    ) -> Result<(), IngestError> where F: FnMut(&[u8]) -> Result<Vec<u8>, IngestError> {
        let was_present = self.files.contains_key(file_key);
        if self.files.len() >= 8192 && !was_present { return Err(IngestError::DshTooManySessions); }
        let file_len = reader.seek(SeekFrom::End(0)).map_err(io_err)?;
        let mut st = self.files.remove(file_key).unwrap_or_default();
        if let Some(id) = file_id { st.file_id = Some(id); }
        let res = self.ingest_zstd_reader_state(&mut st, file_len, reader, received_at_secs, emitted, &mut decompress);
        if res.is_ok() || was_present || st.offset > 0 || st.baseline_offset > 0 || st.session_id.is_some() {
            self.files.insert(file_key.to_string(), st);
        }
        res
    }
    pub fn ingest_zstd_reader<R: Read + Seek, F>(
        &mut self, file_key: &str, reader: &mut R, received_at_secs: i64, decompress: F,
    ) -> Result<Vec<IngestEvent>, IngestError> where F: FnMut(&[u8]) -> Result<Vec<u8>, IngestError> {
        let mut out = Vec::new();
        self.ingest_zstd_reader_into(file_key, None, reader, received_at_secs, &mut out, decompress)?;
        Ok(out)
    }
    fn ingest_zstd_reader_state<R: Read + Seek, F>(
        &mut self, st: &mut DshFileState, file_len: u64, reader: &mut R,
        received_at_secs: i64, emitted: &mut Vec<IngestEvent>, decompress: &mut F,
    ) -> Result<(), IngestError> where F: FnMut(&[u8]) -> Result<Vec<u8>, IngestError> {
        if file_len < st.offset as u64 {
            if let Some(sid) = &st.session_id { self.active_turns.retain(|(id, _)| id != sid); }
            *st = DshFileState { baseline_offset: usize::try_from(file_len).unwrap_or(usize::MAX), offset: 0, file_id: st.file_id, ..Default::default() };
        }
        while (st.offset as u64) < file_len {
            let at = st.offset as u64;
            let Some(end) = scan_zstd_frame_end_from_reader(reader, at, file_len)? else { break; };
            let end_usize = usize::try_from(end).map_err(|_| IngestError::ZstdFrameTooLarge)?;
            let crosses_baseline = end_usize > st.baseline_offset;
            if st.offset == 0 || st.inherited_seed || crosses_baseline {
                let frame_len = usize::try_from(end - at).map_err(|_| IngestError::ZstdFrameTooLarge)?;
                if frame_len > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
                reader.seek(SeekFrom::Start(at)).map_err(io_err)?;
                let mut frame_buf = vec![0u8; frame_len];
                reader.read_exact(&mut frame_buf).map_err(io_err)?;
                let decompressed = decompress_zstd_frame_with(&frame_buf, |f| decompress(f))?;
                let text = String::from_utf8(decompressed).map_err(|_| IngestError::ZstdInvalidFrame("invalid_utf8"))?;
                emitted.extend(self.process_jsonl_text(&text, st, crosses_baseline, received_at_secs)?);
            }
            st.offset = end_usize;
        }
        Ok(())
    }
}
