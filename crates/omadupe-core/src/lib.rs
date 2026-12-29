//! OMA-Dupe core: scan folders, find duplicate files (size + SHA-256 hash,
//! or same-name option), auto-select which copy to keep, trash / move files.
//! Pure logic, no Tauri dependency, so it can be unit-tested headlessly.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FileEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub modified: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DupeGroup {
    pub id: usize,
    pub key: String,
    pub size: u64,
    pub files: Vec<FileEntry>,
    pub wasted: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ScanMode {
    Hash,
    Name,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KeepRule {
    Oldest,
    Newest,
    ShortestPath,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ScanResult {
    pub groups: Vec<DupeGroup>,
    pub scanned_files: usize,
    pub scanned_bytes: u64,
    pub duplicate_files: usize,
    pub wasted_bytes: u64,
    pub cancelled: bool,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Progress {
    pub phase: String,
    pub done: usize,
    pub total: usize,
    pub current: String,
}

fn entry_of(path: &Path) -> Option<FileEntry> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    Some(FileEntry {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        size: meta.len(),
        modified,
    })
}

/// Collect files from folders (and plain files). Symlinked dirs are not followed.
pub fn collect(
    folders: &[String],
    include_subfolders: bool,
    cancel: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> (Vec<FileEntry>, Vec<String>) {
    let mut out = Vec::new();
    let mut errors = Vec::new();
    let mut stack: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
    while let Some(p) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let meta = match std::fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("{}: {e}", p.display()));
                continue;
            }
        };
        if meta.is_file() {
            if let Some(e) = entry_of(&p) {
                out.push(e);
            }
            continue;
        }
        if !meta.is_dir() {
            continue;
        }
        let rd = match std::fs::read_dir(&p) {
            Ok(r) => r,
            Err(e) => {
                errors.push(format!("{}: {e}", p.display()));
                continue;
            }
        };
        for item in rd.flatten() {
            let path = item.path();
            match item.file_type() {
                Ok(t) if t.is_dir() => {
                    if include_subfolders {
                        stack.push(path);
                    }
                }
                Ok(t) if t.is_file() => {
                    if let Some(e) = entry_of(&path) {
                        out.push(e);
                    }
                }
                _ => {}
            }
        }
        progress(Progress {
            phase: "scan".into(),
            done: out.len(),
            total: 0,
            current: p.to_string_lossy().into_owned(),
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    (out, errors)
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.hex_digest())
}

pub fn find_duplicates(
    entries: Vec<FileEntry>,
    mode: ScanMode,
    cancel: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> ScanResult {
    let scanned_files = entries.len();
    let scanned_bytes: u64 = entries.iter().map(|e| e.size).sum();
    let mut errors = Vec::new();
    let mut groups: Vec<DupeGroup> = Vec::new();
    match mode {
        ScanMode::Name => {
            let mut by_name: HashMap<String, Vec<FileEntry>> = HashMap::new();
            for e in entries {
                by_name.entry(e.name.to_lowercase()).or_default().push(e);
            }
            for (key, files) in by_name {
                if files.len() > 1 {
                    let size = files.iter().map(|f| f.size).max().unwrap_or(0);
                    let wasted: u64 = files.iter().map(|f| f.size).sum::<u64>() - files[0].size;
                    groups.push(DupeGroup {
                        id: 0,
                        key,
                        size,
                        files,
                        wasted,
                    });
                }
            }
        }
        ScanMode::Hash => {
            let mut by_size: HashMap<u64, Vec<FileEntry>> = HashMap::new();
            for e in entries {
                if e.size > 0 {
                    by_size.entry(e.size).or_default().push(e);
                }
            }
            let candidates: Vec<FileEntry> = by_size
                .into_values()
                .filter(|v| v.len() > 1)
                .flatten()
                .collect();
            let total = candidates.len();
            let mut by_hash: HashMap<String, Vec<FileEntry>> = HashMap::new();
            for (i, e) in candidates.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                progress(Progress {
                    phase: "hash".into(),
                    done: i,
                    total,
                    current: e.path.clone(),
                });
                match hash_file(Path::new(&e.path)) {
                    Ok(h) => by_hash.entry(h).or_default().push(e),
                    Err(err) => errors.push(format!("{}: {err}", e.path)),
                }
            }
            for (key, files) in by_hash {
                if files.len() > 1 {
                    let size = files[0].size;
                    let wasted = size * (files.len() as u64 - 1);
                    groups.push(DupeGroup {
                        id: 0,
                        key,
                        size,
                        files,
                        wasted,
                    });
                }
            }
        }
    }
    for g in &mut groups {
        g.files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    groups.sort_by(|a, b| b.wasted.cmp(&a.wasted).then(a.key.cmp(&b.key)));
    for (i, g) in groups.iter_mut().enumerate() {
        g.id = i;
    }
    let duplicate_files: usize = groups.iter().map(|g| g.files.len() - 1).sum();
    let wasted_bytes: u64 = groups.iter().map(|g| g.wasted).sum();
    ScanResult {
        groups,
        scanned_files,
        scanned_bytes,
        duplicate_files,
        wasted_bytes,
        cancelled: cancel.load(Ordering::Relaxed),
        errors,
    }
}

pub fn keep_index(files: &[FileEntry], rule: KeepRule) -> usize {
    let mut best = 0usize;
    for (i, f) in files.iter().enumerate().skip(1) {
        let b = &files[best];
        let better = match rule {
            KeepRule::Oldest => f.modified < b.modified,
            KeepRule::Newest => f.modified > b.modified,
            KeepRule::ShortestPath => f.path.len() < b.path.len(),
        };
        if better {
            best = i;
        }
    }
    best
}

pub fn auto_select(groups: &[DupeGroup], rule: KeepRule) -> Vec<String> {
    let mut out = Vec::new();
    for g in groups {
        let keep = keep_index(&g.files, rule);
        for (i, f) in g.files.iter().enumerate() {
            if i != keep {
                out.push(f.path.clone());
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OpResult {
    pub done: usize,
    pub failed: Vec<String>,
    pub freed_bytes: u64,
    pub cancelled: bool,
}

fn trash_dir() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".local/share")
        });
    base.join("Trash/files")
}

/// Move one file to the desktop trash. Prefers `gio trash`, falls back to
/// ~/.local/share/Trash/files with a unique name. Never permanently deletes.
pub fn trash_one(path: &Path) -> Result<u64, String> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if let Ok(out) = std::process::Command::new("gio")
        .arg("trash")
        .arg(path)
        .output()
    {
        if out.status.success() && !path.exists() {
            return Ok(size);
        }
    }
    let dir = trash_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let mut dest = dir.join(&name);
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{name} ({n})"));
        n += 1;
    }
    move_file(path, &dest)?;
    Ok(size)
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(_) => {
            std::fs::copy(from, to).map_err(|e| e.to_string())?;
            std::fs::remove_file(from).map_err(|e| e.to_string())
        }
    }
}

pub fn trash_files(paths: &[String], cancel: &AtomicBool, progress: &dyn Fn(Progress)) -> OpResult {
    let mut r = OpResult::default();
    for (i, p) in paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            r.cancelled = true;
            break;
        }
        progress(Progress {
            phase: "trash".into(),
            done: i,
            total: paths.len(),
            current: p.clone(),
        });
        match trash_one(Path::new(p)) {
            Ok(size) => {
                r.done += 1;
                r.freed_bytes += size;
            }
            Err(e) => r.failed.push(format!("{p}: {e}")),
        }
    }
    r
}

pub fn move_files(
    paths: &[String],
    dest_dir: &str,
    cancel: &AtomicBool,
    progress: &dyn Fn(Progress),
) -> OpResult {
    let mut r = OpResult::default();
    let dest = PathBuf::from(dest_dir);
    if let Err(e) = std::fs::create_dir_all(&dest) {
        r.failed.push(format!("{dest_dir}: {e}"));
        return r;
    }
    for (i, p) in paths.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            r.cancelled = true;
            break;
        }
        progress(Progress {
            phase: "move".into(),
            done: i,
            total: paths.len(),
            current: p.clone(),
        });
        let src = Path::new(p);
        let size = std::fs::metadata(src).map(|m| m.len()).unwrap_or(0);
        let name = src
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".into());
        let mut target = dest.join(&name);
        let mut n = 2;
        while target.exists() {
            let stem = Path::new(&name)
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| name.clone());
            let ext = Path::new(&name)
                .extension()
                .map(|s| format!(".{}", s.to_string_lossy()))
                .unwrap_or_default();
            target = dest.join(format!("{stem} ({n}){ext}"));
            n += 1;
        }
        match move_file(src, &target) {
            Ok(()) => {
                r.done += 1;
                r.freed_bytes += size;
            }
            Err(e) => r.failed.push(format!("{p}: {e}")),
        }
    }
    r
}

// ---- minimal SHA-256 (no external crate) ----
const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total: u64,
}

impl Sha256 {
    fn new() -> Self {
        Sha256 {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total: 0,
        }
    }
    fn update(&mut self, mut data: &[u8]) {
        self.total = self.total.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }
    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            self.state[0],
            self.state[1],
            self.state[2],
            self.state[3],
            self.state[4],
            self.state[5],
            self.state[6],
            self.state[7],
        );
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (s, v) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *s = s.wrapping_add(v);
        }
    }
    fn hex_digest(mut self) -> String {
        let bit_len = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        self.state.iter().map(|s| format!("{s:08x}")).collect()
    }
}
