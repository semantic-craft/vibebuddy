use crate::types::{has_symlink_component, IngestError, MAX_DSH_FRAME_BYTES};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const DEFAULT_DSH_NODE_BIN: &str = "/Applications/DeepSeek Harness.app/Contents/Resources/runtime/primary-runtime/dependencies/node/bin/node";
const HELPER_IO_TIMEOUT: Duration = Duration::from_secs(5);
const NODE_ZSTD_SCRIPT: &str = "const z=require('node:zlib'),M=16*1024*1024;process.stdout.write(Buffer.from('DSHZ'));let b=Buffer.alloc(0);const reply=(s,p)=>{const h=Buffer.allocUnsafe(5);h[0]=s;h.writeUInt32LE(p.length,1);process.stdout.write(h);if(p.length)process.stdout.write(p);};process.stdin.on('data',c=>{b=b.length?Buffer.concat([b,c]):c;while(b.length>=4){const n=b.readUInt32LE(0);if(n>M){reply(1,Buffer.from('frame_too_large'));process.exit(1);}if(b.length<4+n)break;const f=b.subarray(4,4+n);b=b.subarray(4+n);try{reply(0,z.zstdDecompressSync(f,{maxOutputLength:M}));}catch(e){reply(1,Buffer.from((e&&typeof e.code==='string'&&e.code?e.code:'node_decompress_failed').slice(0,128),'utf8'));}}});process.stdin.on('end',()=>process.exit(0));";

enum HelperReq { Decompress(Vec<u8>, mpsc::SyncSender<Result<Vec<u8>, IngestError>>) }
pub struct DshNodeZstdHelper { child: Child, req_tx: Option<mpsc::SyncSender<HelperReq>>, io_join: Option<JoinHandle<()>>, dead: Arc<AtomicBool> }

fn validate_node_bin(node_bin: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(node_bin).map_err(|e| if e.kind() == ErrorKind::NotFound { "未找到 DeepSeek Harness 解压运行时".into() } else { format!("无法读取 DeepSeek Harness 解压运行时: {e}") })?;
    if meta.file_type().is_symlink() { return Err("解压运行时无效（不能为符号链接）".into()); }
    if !meta.is_file() { return Err("解压运行时无效（不是常规文件）".into()); }
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; if (meta.permissions().mode() & 0o111) == 0 { return Err("解压运行时无效（不可执行）".into()); } }
    let parent = node_bin.parent().ok_or_else(|| "解压运行时路径无效".to_string())?;
    let pm = fs::symlink_metadata(parent).map_err(|e| format!("无法读取解压运行时目录: {e}"))?;
    if pm.file_type().is_symlink() || !pm.is_dir() { return Err("解压运行时目录无效（不能为符号链接）".into()); }
    let apps = Path::new("/Applications");
    if (node_bin.starts_with(apps) && has_symlink_component(apps, node_bin))
        || std::env::var_os("HOME").map(PathBuf::from).is_some_and(|h| node_bin.starts_with(&h) && has_symlink_component(&h, node_bin)) { return Err("解压运行时路径包含符号链接".into()); }
    Ok(())
}
fn roundtrip_wire(stdin: &mut ChildStdin, stdout: &mut ChildStdout, frame: &[u8]) -> Result<Result<Vec<u8>, IngestError>, IngestError> {
    let len_u32 = u32::try_from(frame.len()).map_err(|_| IngestError::ZstdFrameTooLarge)?;
    if stdin.write_all(&len_u32.to_le_bytes()).is_err() || stdin.write_all(frame).is_err() || stdin.flush().is_err() { return Err(IngestError::ZstdInvalidFrame("node_helper_died")); }
    let mut hdr = [0u8; 5];
    if stdout.read_exact(&mut hdr).is_err() { return Err(IngestError::ZstdInvalidFrame("node_helper_died")); }
    let out_len = u32::from_le_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
    if out_len > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
    let mut payload = vec![0u8; out_len];
    if stdout.read_exact(&mut payload).is_err() { return Err(IngestError::ZstdInvalidFrame("node_helper_died")); }
    if hdr[0] == 0 { return Ok(Ok(payload)); }
    let msg = String::from_utf8_lossy(&payload);
    if msg.contains("ZSTD_ERR_BUFFER_TOO_SMALL") || msg.contains("ERR_BUFFER_TOO_LARGE") || msg.contains("frame_too_large") { Ok(Err(IngestError::ZstdFrameTooLarge)) }
    else { Ok(Err(IngestError::ZstdInvalidFrame("node_decompress_failed"))) }
}
fn run_helper_io(mut stdin: ChildStdin, mut stdout: ChildStdout, ready_tx: mpsc::SyncSender<Result<(), String>>, req_rx: mpsc::Receiver<HelperReq>, dead: Arc<AtomicBool>) {
    let mut magic = [0u8; 4];
    match stdout.read_exact(&mut magic) {
        Ok(()) if &magic == b"DSHZ" => { let _ = ready_tx.send(Ok(())); }
        Ok(()) => { dead.store(true, Ordering::SeqCst); let _ = ready_tx.send(Err("DeepSeek Harness 解压运行时握手无效".into())); return; }
        Err(e) => { dead.store(true, Ordering::SeqCst); let _ = ready_tx.send(Err(format!("DeepSeek Harness 解压运行时握手失败: {e}"))); return; }
    }
    while let Ok(HelperReq::Decompress(frame, resp_tx)) = req_rx.recv() {
        match roundtrip_wire(&mut stdin, &mut stdout, &frame) {
            Ok(res) => { let _ = resp_tx.send(res); }
            Err(pipe_err) => { dead.store(true, Ordering::SeqCst); let _ = resp_tx.send(Err(pipe_err)); break; }
        }
    }
}
fn cleanup_child(child: &mut Child, io_join: &mut Option<JoinHandle<()>>, force_kill: bool) {
    if !force_kill {
        let deadline = Instant::now() + Duration::from_millis(150);
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
                _ => { let _ = child.kill(); let _ = child.wait(); break; }
            }
        }
    } else { let _ = child.kill(); let _ = child.wait(); }
    if let Some(j) = io_join.take() { let _ = j.join(); }
}
impl DshNodeZstdHelper {
    pub fn spawn(node_bin: &Path) -> Result<Self, String> {
        validate_node_bin(node_bin)?;
        let mut child = Command::new(node_bin).env_clear().env("PATH", "/usr/bin:/bin").env("ELECTRON_RUN_AS_NODE", "1")
            .args(["-e", NODE_ZSTD_SCRIPT]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().map_err(|e| format!("启动 DeepSeek Harness 解压运行时失败: {e}"))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill(); let _ = child.wait(); return Err("解压运行时管道不可用".into());
        };
        let ((ready_tx, ready_rx), (req_tx, req_rx), dead) = (mpsc::sync_channel(1), mpsc::sync_channel(1), Arc::new(AtomicBool::new(false)));
        let d_thread = Arc::clone(&dead);
        let mut io_join = Some(thread::Builder::new().name("sonori-dsh-zstd-io".into()).spawn(move || run_helper_io(stdin, stdout, ready_tx, req_rx, d_thread))
            .map_err(|e| { let _ = child.kill(); let _ = child.wait(); format!("启动解压读写线程失败: {e}") })?);
        match ready_rx.recv_timeout(HELPER_IO_TIMEOUT) {
            Ok(Ok(())) => Ok(Self { child, req_tx: Some(req_tx), io_join, dead }),
            Ok(Err(e)) => { drop(req_tx); cleanup_child(&mut child, &mut io_join, true); Err(e) }
            Err(e) => {
                drop(req_tx); cleanup_child(&mut child, &mut io_join, true);
                Err(if matches!(e, mpsc::RecvTimeoutError::Timeout) { "DeepSeek Harness 解压运行时启动超时" } else { "DeepSeek Harness 解压运行时握手失败" }.into())
            }
        }
    }
    pub fn is_dead(&mut self) -> bool { self.dead.load(Ordering::SeqCst) || self.req_tx.is_none() || !matches!(self.child.try_wait(), Ok(None)) }
    fn abort(&mut self) { self.dead.store(true, Ordering::SeqCst); self.req_tx = None; cleanup_child(&mut self.child, &mut self.io_join, true); }
    pub fn decompress_frame(&mut self, frame: &[u8]) -> Result<Vec<u8>, IngestError> {
        if frame.len() > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
        if self.is_dead() { return Err(IngestError::ZstdInvalidFrame("node_helper_died")); }
        let (resp_tx, resp_rx) = mpsc::sync_channel(1);
        if self.req_tx.as_ref().is_none_or(|tx| tx.send(HelperReq::Decompress(frame.to_vec(), resp_tx)).is_err()) {
            self.abort(); return Err(IngestError::ZstdInvalidFrame("node_helper_died"));
        }
        match resp_rx.recv_timeout(HELPER_IO_TIMEOUT) { Ok(res) => res, Err(_) => { self.abort(); Err(IngestError::ZstdInvalidFrame("node_helper_died")) } }
    }
}
impl Drop for DshNodeZstdHelper {
    fn drop(&mut self) { self.req_tx = None; cleanup_child(&mut self.child, &mut self.io_join, self.dead.load(Ordering::SeqCst)); }
}
