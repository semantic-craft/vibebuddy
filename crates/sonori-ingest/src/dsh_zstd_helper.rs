use crate::types::{IngestError, MAX_DSH_FRAME_BYTES};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_DSH_NODE_BIN: &str =
    "/Applications/DeepSeek Harness.app/Contents/Resources/runtime/primary-runtime/dependencies/node/bin/node";

const NODE_ZSTD_SCRIPT: &str = "\
const z=require('node:zlib'),M=16*1024*1024;process.stdout.write(Buffer.from('DSHZ'));let b=Buffer.alloc(0);
const reply=(s,p)=>{const h=Buffer.allocUnsafe(5);h[0]=s;h.writeUInt32LE(p.length,1);process.stdout.write(h);if(p.length)process.stdout.write(p);};
process.stdin.on('data',c=>{b=b.length?Buffer.concat([b,c]):c;while(b.length>=4){const n=b.readUInt32LE(0);
if(n>M){reply(1,Buffer.from('frame_too_large'));process.exit(1);}if(b.length<4+n)break;
const f=b.subarray(4,4+n);b=b.subarray(4+n);
try{reply(0,z.zstdDecompressSync(f,{maxOutputLength:M}));}
catch(e){reply(1,Buffer.from((e&&typeof e.code==='string'&&e.code?e.code:'node_decompress_failed').slice(0,128),'utf8'));}}});
process.stdin.on('end',()=>process.exit(0));";

pub struct DshNodeZstdHelper {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
}

fn validate_node_bin(node_bin: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(node_bin).map_err(|err| {
        if err.kind() == ErrorKind::NotFound { "未找到 DeepSeek Harness 解压运行时".to_string() }
        else { format!("无法读取 DeepSeek Harness 解压运行时: {err}") }
    })?;
    if meta.file_type().is_symlink() { return Err("解压运行时无效（不能为符号链接）".to_string()); }
    if !meta.is_file() { return Err("解压运行时无效（不是常规文件）".to_string()); }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if (meta.permissions().mode() & 0o111) == 0 { return Err("解压运行时无效（不可执行）".to_string()); }
    }
    Ok(())
}

impl DshNodeZstdHelper {
    pub fn spawn(node_bin: &Path) -> Result<Self, String> {
        validate_node_bin(node_bin)?;
        let mut child = Command::new(node_bin)
            .env_clear().env("PATH", "/usr/bin:/bin").env("ELECTRON_RUN_AS_NODE", "1")
            .args(["-e", NODE_ZSTD_SCRIPT]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
            .spawn().map_err(|err| format!("启动 DeepSeek Harness 解压运行时失败: {err}"))?;
        let stdin = child.stdin.take();
        let mut stdout = child.stdout.take();
        let mut magic = [0u8; 4];
        let ready = stdout.as_mut()
            .ok_or_else(|| "解压运行时标准输出不可用".to_string())
            .and_then(|out| out.read_exact(&mut magic).map_err(|err| format!("DeepSeek Harness 解压运行时握手失败: {err}")))
            .and_then(|()| if &magic == b"DSHZ" { Ok(()) } else { Err("DeepSeek Harness 解压运行时握手无效".to_string()) });
        if let Err(err) = ready {
            drop(stdin); drop(stdout); let _ = child.kill(); let _ = child.wait();
            return Err(err);
        }
        Ok(Self { child, stdin, stdout })
    }

    pub fn is_dead(&mut self) -> bool {
        self.stdin.is_none() || self.stdout.is_none() || !matches!(self.child.try_wait(), Ok(None))
    }

    pub fn decompress_frame(&mut self, frame: &[u8]) -> Result<Vec<u8>, IngestError> {
        if frame.len() > MAX_DSH_FRAME_BYTES { return Err(IngestError::ZstdFrameTooLarge); }
        let len_u32 = u32::try_from(frame.len()).map_err(|_| IngestError::ZstdFrameTooLarge)?;
        let (Some(stdin), Some(stdout)) = (self.stdin.as_mut(), self.stdout.as_mut()) else {
            return Err(IngestError::ZstdInvalidFrame("node_helper_died"));
        };
        if stdin.write_all(&len_u32.to_le_bytes()).is_err() || stdin.write_all(frame).is_err() || stdin.flush().is_err() {
            (self.stdin, self.stdout) = (None, None);
            return Err(IngestError::ZstdInvalidFrame("node_helper_died"));
        }
        let mut hdr = [0u8; 5];
        if stdout.read_exact(&mut hdr).is_err() {
            (self.stdin, self.stdout) = (None, None);
            return Err(IngestError::ZstdInvalidFrame("node_helper_died"));
        }
        let out_len = u32::from_le_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
        if out_len > MAX_DSH_FRAME_BYTES {
            (self.stdin, self.stdout) = (None, None);
            return Err(IngestError::ZstdFrameTooLarge);
        }
        let mut payload = vec![0u8; out_len];
        if stdout.read_exact(&mut payload).is_err() {
            (self.stdin, self.stdout) = (None, None);
            return Err(IngestError::ZstdInvalidFrame("node_helper_died"));
        }
        if hdr[0] == 0 { return Ok(payload); }
        let msg = String::from_utf8_lossy(&payload);
        if msg.contains("ZSTD_ERR_BUFFER_TOO_SMALL") || msg.contains("ERR_BUFFER_TOO_LARGE") || msg.contains("frame_too_large") {
            Err(IngestError::ZstdFrameTooLarge)
        } else {
            Err(IngestError::ZstdInvalidFrame("node_decompress_failed"))
        }
    }
}

impl Drop for DshNodeZstdHelper {
    fn drop(&mut self) {
        drop(self.stdin.take());
        drop(self.stdout.take());
        let deadline = Instant::now() + Duration::from_millis(150);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
                _ => break,
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
