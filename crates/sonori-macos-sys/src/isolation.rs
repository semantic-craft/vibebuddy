use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

unsafe extern "C" {
    fn flock(fd: std::ffi::c_int, operation: std::ffi::c_int) -> std::ffi::c_int;
    fn getuid() -> u32;
}

const LOCK_EX: std::ffi::c_int = 2;
const LOCK_NB: std::ffi::c_int = 4;

#[derive(Debug)]
pub struct VerificationSession {
    pub domain: String,
    pub directory: PathBuf,
    pub pid: u32,
    pub caller_data_directory: Option<PathBuf>,
    lock_file: Option<File>,
    cleaned: bool,
}

impl VerificationSession {
    pub const PREFIX: &'static str = "SonoriUISmoke-";
    pub const MARKER_FILE: &'static str = "verification-session.json";
    pub const LOCK_FILE: &'static str = "writer.lock";

    pub fn acquire_and_recover(
        temp_root: &Path,
        pid: u32,
        caller_data_directory: Option<&Path>,
    ) -> Result<Self, String> {
        let canonical_root = temp_root
            .canonicalize()
            .unwrap_or_else(|_| temp_root.to_path_buf());
        Self::recover_abandoned(&canonical_root, caller_data_directory)?;

        let uuid = generate_uuid_v4()?;
        let domain = format!("{}{}", Self::PREFIX, uuid);
        let directory = canonical_root.join(&domain);

        fs::DirBuilder::new()
            .mode(0o700)
            .create(&directory)
            .map_err(|e| format!("failed to create {}: {}", directory.display(), e))?;

        let lock_path = directory.join(Self::LOCK_FILE);
        let lock_file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&lock_path)
            .map_err(|e| format!("failed to open {}: {}", lock_path.display(), e))?;

        if !try_exclusive_flock(&lock_file) {
            let _ = fs::remove_dir_all(&directory);
            return Err(format!("failed to lock {}", lock_path.display()));
        }

        let marker_path = directory.join(Self::MARKER_FILE);
        let marker_tmp = directory.join("verification-session.json.tmp");
        let payload = serde_json::json!({
            "domain": domain,
            "pid": pid.to_string(),
        });
        let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
        if let Err(e) = write_atomic(&marker_tmp, &marker_path, &bytes) {
            let _ = fs::remove_dir_all(&directory);
            return Err(e);
        }

        Ok(Self {
            domain,
            directory,
            pid,
            caller_data_directory: caller_data_directory.map(Path::to_path_buf),
            lock_file: Some(lock_file),
            cleaned: false,
        })
    }

    pub fn recover_abandoned(
        temp_root: &Path,
        caller_data_directory: Option<&Path>,
    ) -> Result<Vec<PathBuf>, String> {
        let mut recovered = Vec::new();
        let entries = match fs::read_dir(temp_root) {
            Ok(it) => it,
            Err(_) => return Ok(recovered),
        };
        let current_uid = unsafe { getuid() };

        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(caller) = caller_data_directory {
                if path == caller {
                    continue;
                }
            }
            if !Self::is_owned_candidate(&path, current_uid) {
                continue;
            }
            let lock_path = path.join(Self::LOCK_FILE);
            let Ok(lock_file) = OpenOptions::new().read(true).write(true).open(&lock_path) else {
                continue;
            };
            if try_exclusive_flock(&lock_file) && Self::is_owned_candidate(&path, current_uid) {
                if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                    remove_preference_plist_if_exists(name);
                }
                let _ = fs::remove_dir_all(&path);
                recovered.push(path);
            }
        }
        Ok(recovered)
    }

    fn is_owned_candidate(path: &Path, expected_uid: u32) -> bool {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            return false;
        };
        let Some(uuid_part) = name.strip_prefix(Self::PREFIX) else {
            return false;
        };
        if !is_valid_uuid_format(uuid_part) {
            return false;
        }
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        if !meta.is_dir() || meta.uid() != expected_uid {
            return false;
        }
        let marker_path = path.join(Self::MARKER_FILE);
        let lock_path = path.join(Self::LOCK_FILE);
        let (Ok(m_meta), Ok(l_meta)) = (
            fs::symlink_metadata(&marker_path),
            fs::symlink_metadata(&lock_path),
        ) else {
            return false;
        };
        if !m_meta.is_file() || !l_meta.is_file() {
            return false;
        }
        let Ok(raw) = fs::read_to_string(&marker_path) else {
            return false;
        };
        let Ok(record) = serde_json::from_str::<BTreeMap<String, String>>(&raw) else {
            return false;
        };
        record.get("domain").map(String::as_str) == Some(name)
    }

    pub fn cleanup(&mut self) -> Result<(), String> {
        if self.cleaned {
            return Ok(());
        }
        let current_uid = unsafe { getuid() };
        if self.directory.exists() && Self::is_owned_candidate(&self.directory, current_uid) {
            remove_preference_plist_if_exists(&self.domain);
            fs::remove_dir_all(&self.directory)
                .map_err(|e| format!("failed to remove {}: {}", self.directory.display(), e))?;
        }
        self.lock_file.take();
        self.cleaned = true;
        Ok(())
    }
}

impl Drop for VerificationSession {
    fn drop(&mut self) {
        let _ = self.cleanup();
    }
}

pub(crate) fn try_exclusive_flock(file: &File) -> bool {
    let rc = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    rc == 0
}

pub(crate) fn write_atomic(tmp_path: &Path, final_path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = File::create(tmp_path)
        .map_err(|e| format!("failed to create {}: {}", tmp_path.display(), e))?;
    f.write_all(bytes)
        .map_err(|e| format!("failed to write {}: {}", tmp_path.display(), e))?;
    f.sync_all()
        .map_err(|e| format!("failed to sync {}: {}", tmp_path.display(), e))?;
    fs::rename(tmp_path, final_path).map_err(|e| {
        format!(
            "failed to rename {} -> {}: {}",
            tmp_path.display(),
            final_path.display(),
            e
        )
    })
}

pub(crate) fn remove_preference_plist_if_exists(domain: &str) {
    if let Ok(home) = std::env::var("HOME") {
        let plist = Path::new(&home)
            .join("Library/Preferences")
            .join(format!("{domain}.plist"));
        let _ = fs::remove_file(plist);
    }
}

pub(crate) fn generate_uuid_v4() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    let mut f =
        File::open("/dev/urandom").map_err(|e| format!("failed to open /dev/urandom: {e}"))?;
    f.read_exact(&mut bytes)
        .map_err(|e| format!("failed to read /dev/urandom: {e}"))?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    ))
}

pub(crate) fn is_valid_uuid_format(s: &str) -> bool {
    if s.len() != 36 {
        return false;
    }
    for (idx, ch) in s.chars().enumerate() {
        if matches!(idx, 8 | 13 | 18 | 23) {
            if ch != '-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

pub fn sha256_digest(input: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity((input.len() + 9).div_ceil(64) * 64);
    msg.extend_from_slice(input);
    msg.push(0x80);
    while !(msg.len() + 8).is_multiple_of(64) {
        msg.push(0x00);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in chunk.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn sha256_hex_with_alphabet(input: &[u8], alphabet: &[u8; 16]) -> String {
    let digest = sha256_digest(input);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(alphabet[(b >> 4) as usize] as char);
        out.push(alphabet[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn sha256_hex_upper(input: &[u8]) -> String {
    sha256_hex_with_alphabet(input, b"0123456789ABCDEF")
}

pub fn sha256_hex_lower(input: &[u8]) -> String {
    sha256_hex_with_alphabet(input, b"0123456789abcdef")
}
