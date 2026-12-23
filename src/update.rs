//! Zero-dependency GitHub Releases updater for portable Vane installations.
//! Checks release.json, prefers EXE-only updates when libmpv is unchanged,
//! verifies SHA-256 hashes, and swaps running binaries via same-volume rename.
use std::{
    collections::BTreeMap,
    env,
    fs::{self, File},
    io::{self, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const CURRENT_MPV_BUILD: &str = env!("VANE_MPV_BUILD");
pub const RELEASE_BASE_URL: &str = "https://github.com/Jaynik-S/Vane/releases";
const MANIFEST_URL: &str = "https://github.com/Jaynik-S/Vane/releases/latest/download/release.json";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateKind {
    ExeOnly,
    FullZip,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchAssets {
    pub exe: String,
    pub exe_sha256: String,
    pub exe_size: u64,
    pub zip: String,
    pub zip_sha256: String,
    pub zip_size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub version: String,
    pub mpv_build: String,
    pub x86_64: Option<ArchAssets>,
    pub aarch64: Option<ArchAssets>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatePlan {
    pub version: String,
    pub mpv_build: String,
    pub kind: UpdateKind,
    pub asset_name: String,
    pub download_url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdatePlan),
    Installing(UpdatePlan),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    CheckDone {
        manual: bool,
        result: Result<Option<UpdatePlan>, String>,
    },
    InstallDone(Result<PathBuf, String>),
}

pub fn current_arch() -> Option<&'static str> {
    if cfg!(target_arch = "aarch64") {
        Some("aarch64")
    } else if cfg!(target_arch = "x86_64") {
        Some("x86_64")
    } else {
        None
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    if bytes >= MB as u64 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= KB as u64 {
        format!("{} KB", (bytes as f64 / KB).round() as u64)
    } else {
        format!("{bytes} B")
    }
}

pub fn parse_version(text: &str) -> Option<(u64, u64, u64)> {
    let clean = text.trim();
    let clean = clean.strip_prefix('v').or_else(|| clean.strip_prefix('V')).unwrap_or(clean);
    let mut parts = clean.split('.');
    let major = parse_uint(parts.next()?)?;
    let minor = parse_uint(parts.next()?)?;
    let patch = parse_uint(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_uint(part: &str) -> Option<u64> {
    if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

fn is_valid_asset_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains("..")
        && !name.contains(':')
        && name.bytes().all(|b| (0x21..=0x7E).contains(&b))
}

fn normalize_sha256(text: &str) -> Option<String> {
    let s = text.trim().to_ascii_lowercase();
    if s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(s)
    } else {
        None
    }
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let root = parse_json(text)?;
        let obj = root
            .as_object()
            .ok_or_else(|| "Update manifest must be a JSON object.".to_string())?;
        let version = req_str(obj, "version")?;
        if parse_version(&version).is_none() {
            return Err(format!("Invalid release version: {version}"));
        }
        let mpv_build = req_str(obj, "mpv_build")?;
        if mpv_build.trim().is_empty() {
            return Err("Missing mpv_build in update manifest.".into());
        }
        let x86_64 = parse_arch_assets(obj.get("x86_64"))?;
        let aarch64 = parse_arch_assets(obj.get("aarch64"))?;
        Ok(Self {
            version: version.trim().trim_start_matches(['v', 'V']).to_string(),
            mpv_build: mpv_build.trim().to_string(),
            x86_64,
            aarch64,
        })
    }

    pub fn assets_for(&self, arch: &str) -> Option<&ArchAssets> {
        match arch {
            "x86_64" => self.x86_64.as_ref(),
            "aarch64" => self.aarch64.as_ref(),
            _ => None,
        }
    }
}

fn parse_arch_assets(value: Option<&Json>) -> Result<Option<ArchAssets>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    if matches!(value, Json::Null) {
        return Ok(None);
    }
    let obj = value
        .as_object()
        .ok_or_else(|| "Architecture entry must be an object.".to_string())?;
    let exe = req_str(obj, "exe")?;
    let zip = req_str(obj, "zip")?;
    if !is_valid_asset_name(&exe) || !is_valid_asset_name(&zip) {
        return Err("Invalid asset filename in update manifest.".into());
    }
    let exe_sha256 = normalize_sha256(&req_str(obj, "exe_sha256")?)
        .ok_or_else(|| "Invalid exe_sha256 in update manifest.".to_string())?;
    let zip_sha256 = normalize_sha256(&req_str(obj, "zip_sha256")?)
        .ok_or_else(|| "Invalid zip_sha256 in update manifest.".to_string())?;
    let exe_size = req_u64(obj, "exe_size")?;
    let zip_size = req_u64(obj, "zip_size")?;
    Ok(Some(ArchAssets {
        exe,
        exe_sha256,
        exe_size,
        zip,
        zip_sha256,
        zip_size,
    }))
}

fn req_str(obj: &BTreeMap<String, Json>, key: &str) -> Result<String, String> {
    match obj.get(key) {
        Some(Json::Str(s)) => Ok(s.clone()),
        _ => Err(format!("Missing string field '{key}' in update manifest.")),
    }
}

fn req_u64(obj: &BTreeMap<String, Json>, key: &str) -> Result<u64, String> {
    match obj.get(key) {
        Some(Json::Num(n)) => Ok(*n),
        _ => Err(format!("Missing integer field '{key}' in update manifest.")),
    }
}

pub fn plan_update(
    current_version: &str,
    current_mpv_build: &str,
    arch: &str,
    manifest: &Manifest,
) -> Result<Option<UpdatePlan>, String> {
    let current = parse_version(current_version)
        .ok_or_else(|| format!("Invalid current version: {current_version}"))?;
    let remote = parse_version(&manifest.version)
        .ok_or_else(|| format!("Invalid remote version: {}", manifest.version))?;
    if remote <= current {
        return Ok(None);
    }
    let assets = manifest
        .assets_for(arch)
        .ok_or_else(|| format!("No {arch} release asset found for v{}.", manifest.version))?;
    let (kind, asset_name, sha256, size) = if manifest.mpv_build == current_mpv_build {
        (
            UpdateKind::ExeOnly,
            assets.exe.clone(),
            assets.exe_sha256.clone(),
            assets.exe_size,
        )
    } else {
        (
            UpdateKind::FullZip,
            assets.zip.clone(),
            assets.zip_sha256.clone(),
            assets.zip_size,
        )
    };
    let download_url = format!(
        "{RELEASE_BASE_URL}/download/v{}/{asset_name}",
        manifest.version
    );
    Ok(Some(UpdatePlan {
        version: manifest.version.clone(),
        mpv_build: manifest.mpv_build.clone(),
        kind,
        asset_name,
        download_url,
        sha256,
        size,
    }))
}

fn system_tool(name: &str) -> PathBuf {
    if let Some(root) = env::var_os("SystemRoot") {
        let candidate = PathBuf::from(root).join("System32").join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(name)
}

fn fetch_text(url: &str) -> Result<String, String> {
    let output = Command::new(system_tool("curl.exe"))
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-fsSL",
            "--retry",
            "2",
            "--connect-timeout",
            "10",
            "--max-time",
            "20",
            "-H",
            "Cache-Control: no-cache",
            url,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Could not run curl.exe: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        let msg = err.trim();
        return Err(if msg.is_empty() {
            "Could not reach GitHub Releases.".into()
        } else {
            format!("Update check failed: {msg}")
        });
    }
    String::from_utf8(output.stdout).map_err(|_| "Update manifest was not valid UTF-8.".into())
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    let status = Command::new(system_tool("curl.exe"))
        .creation_flags(CREATE_NO_WINDOW)
        .args([
            "-fsSL",
            "--retry",
            "2",
            "--connect-timeout",
            "10",
            "--max-time",
            "300",
            url,
            "-o",
        ])
        .arg(dest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Could not run curl.exe: {e}"))?;
    if !status.status.success() {
        let _ = fs::remove_file(dest);
        let err = String::from_utf8_lossy(&status.stderr);
        let msg = err.trim();
        return Err(if msg.is_empty() {
            "Could not download update package.".into()
        } else {
            format!("Download failed: {msg}")
        });
    }
    Ok(())
}

fn extract_zip(archive: &Path, out_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("Could not create staging folder: {e}"))?;
    let output = Command::new(system_tool("tar.exe"))
        .creation_flags(CREATE_NO_WINDOW)
        .args(["-xf"])
        .arg(archive)
        .arg("-C")
        .arg(out_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Could not run tar.exe: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Could not extract update ZIP: {}", err.trim()));
    }
    Ok(())
}

fn verify_pe_magic(path: &Path) -> Result<(), String> {
    let mut file = File::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut magic = [0u8; 2];
    file.read_exact(&mut magic)
        .map_err(|_| format!("Downloaded file {} is incomplete.", path.display()))?;
    if magic != *b"MZ" {
        return Err(format!(
            "Downloaded file {} is not a valid Windows binary.",
            path.display()
        ));
    }
    Ok(())
}

fn verify_sha256(path: &Path, expected_hex: &str) -> Result<(), String> {
    let actual = sha256_file(path).map_err(|e| format!("Could not verify checksum: {e}"))?;
    if !actual.eq_ignore_ascii_case(expected_hex) {
        return Err("Update checksum mismatch. Keeping the current version.".into());
    }
    Ok(())
}

fn ensure_dir_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(format!(".vane-write-test-{}", std::process::id()));
    match File::create(&probe) {
        Ok(f) => {
            drop(f);
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(e) => Err(format!(
            "Cannot write to {} ({e}). Move Vane to a writable folder or download manually.",
            dir.display()
        )),
    }
}

/// Atomically replaces `target` with `staged` on the same volume, parking the
/// running/loaded `target` at `backup`. Rolls back if the second rename fails.
pub fn swap_file(target: &Path, staged: &Path, backup: &Path) -> Result<(), String> {
    let had_target = target.exists();
    if had_target {
        let _ = fs::remove_file(backup);
        fs::rename(target, backup)
            .map_err(|e| format!("Could not move {}: {e}", target.display()))?;
    }
    if let Err(e) = fs::rename(staged, target) {
        if had_target {
            let _ = fs::rename(backup, target);
        }
        return Err(format!("Could not install {}: {e}", target.display()));
    }
    Ok(())
}

pub fn check() -> Result<Option<UpdatePlan>, String> {
    let arch = current_arch().ok_or_else(|| "Unsupported CPU architecture.".to_string())?;
    let text = fetch_text(MANIFEST_URL)?;
    let manifest = Manifest::parse(&text)?;
    plan_update(CURRENT_VERSION, CURRENT_MPV_BUILD, arch, &manifest)
}

pub fn install(plan: &UpdatePlan) -> Result<PathBuf, String> {
    let current_exe = env::current_exe().map_err(|e| e.to_string())?;
    let dir = current_exe
        .parent()
        .ok_or_else(|| "Could not determine Vane install folder.".to_string())?;
    ensure_dir_writable(dir)?;
    let pid = std::process::id();

    match plan.kind {
        UpdateKind::ExeOnly => {
            let staged = dir.join(format!("vane.exe.update-{pid}"));
            let backup = dir.join(format!("vane.exe.old-{pid}"));
            let result = (|| {
                download_file(&plan.download_url, &staged)?;
                verify_sha256(&staged, &plan.sha256)?;
                verify_pe_magic(&staged)?;
                swap_file(&current_exe, &staged, &backup)?;
                Ok(current_exe.clone())
            })();
            if result.is_err() {
                let _ = fs::remove_file(&staged);
            }
            result
        }
        UpdateKind::FullZip => {
            let archive = dir.join(format!("vane-update-{pid}.zip"));
            let staging = dir.join(format!(".vane-update-{pid}"));
            let exe_backup = dir.join(format!("vane.exe.old-{pid}"));
            let dll_path = dir.join("libmpv-2.dll");
            let dll_backup = dir.join(format!("libmpv-2.dll.old-{pid}"));
            let result = (|| {
                download_file(&plan.download_url, &archive)?;
                verify_sha256(&archive, &plan.sha256)?;
                extract_zip(&archive, &staging)?;
                let staged_exe = staging.join("vane.exe");
                let staged_dll = staging.join("libmpv-2.dll");
                verify_pe_magic(&staged_exe)?;
                verify_pe_magic(&staged_dll)?;

                swap_file(&dll_path, &staged_dll, &dll_backup)?;
                if let Err(e) = swap_file(&current_exe, &staged_exe, &exe_backup) {
                    // Roll back the DLL swap so exe and libmpv remain matched.
                    let _ = fs::remove_file(&dll_path);
                    let _ = fs::rename(&dll_backup, &dll_path);
                    return Err(e);
                }

                // Refresh bundled helper scripts and docs best-effort.
                for rel in [
                    "Register-Vane.cmd",
                    "Register-Vane.ps1",
                    "Unregister-Vane.cmd",
                    "README.md",
                    "ARCHITECTURE.md",
                ] {
                    let src = staging.join(rel);
                    if src.is_file() {
                        let _ = fs::copy(&src, dir.join(rel));
                    }
                }
                let src_png = staging.join("assets").join("player.png");
                if src_png.is_file() {
                    let assets_dir = dir.join("assets");
                    let _ = fs::create_dir_all(&assets_dir);
                    let _ = fs::copy(&src_png, assets_dir.join("player.png"));
                }
                Ok(current_exe.clone())
            })();
            let _ = fs::remove_file(&archive);
            let _ = fs::remove_dir_all(&staging);
            result
        }
    }
}

pub fn cleanup_old_files() {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            cleanup_old_files_in(dir);
        }
    }
}

pub fn cleanup_old_files_in(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_old_bin = name.starts_with("vane.exe.old")
            || name.starts_with("libmpv-2.dll.old")
            || name.starts_with("vane.exe.update-")
            || name.starts_with("vane-update-") && name.ends_with(".zip")
            || name.starts_with(".vane-write-test-");
        let is_staging = name.starts_with(".vane-update-");
        let path = entry.path();
        if is_staging {
            let _ = fs::remove_dir_all(path);
        } else if is_old_bin {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn spawn_updated(exe: &Path, reopen: Option<&Path>) -> Result<(), String> {
    let mut cmd = Command::new(exe);
    if let Some(file) = reopen {
        cmd.arg(file);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Updated, but could not restart Vane: {e}"))
}

// --- Minimal JSON parser for release.json ---

#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Num(u64),
    Str(String),
    Obj(BTreeMap<String, Json>),
    Arr(Vec<Json>),
}

impl Json {
    fn as_object(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Obj(m) => Some(m),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self
            .bytes
            .get(self.pos)
            .is_some_and(|b| matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn expect(&mut self, expected: u8) -> Result<(), String> {
        match self.next() {
            Some(b) if b == expected => Ok(()),
            _ => Err(format!(
                "Invalid JSON: expected '{}' at byte {}.",
                expected as char, self.pos
            )),
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => Ok(Json::Str(self.parse_string()?)),
            Some(b't') => {
                self.expect_bytes(b"true")?;
                Ok(Json::Bool(true))
            }
            Some(b'f') => {
                self.expect_bytes(b"false")?;
                Ok(Json::Bool(false))
            }
            Some(b'n') => {
                self.expect_bytes(b"null")?;
                Ok(Json::Null)
            }
            Some(b'0'..=b'9') => Ok(Json::Num(self.parse_u64()?)),
            _ => Err(format!("Invalid JSON value at byte {}.", self.pos)),
        }
    }

    fn expect_bytes(&mut self, lit: &[u8]) -> Result<(), String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(())
        } else {
            Err(format!("Invalid JSON token at byte {}.", self.pos))
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.expect(b'{')?;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Obj(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect(b':')?;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b'}') => break,
                _ => return Err("Invalid JSON object terminator.".into()),
            }
        }
        Ok(Json::Obj(map))
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b']') => break,
                _ => return Err("Invalid JSON array terminator.".into()),
            }
        }
        Ok(Json::Arr(items))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.next() {
            match b {
                b'"' => return Ok(out),
                b'\\' => match self.next() {
                    Some(b'"') => out.push('"'),
                    Some(b'\\') => out.push('\\'),
                    Some(b'/') => out.push('/'),
                    Some(b'b') => out.push('\u{0008}'),
                    Some(b'f') => out.push('\u{000C}'),
                    Some(b'n') => out.push('\n'),
                    Some(b'r') => out.push('\r'),
                    Some(b't') => out.push('\t'),
                    Some(b'u') => {
                        let code = self.parse_hex4()?;
                        let ch = char::from_u32(code as u32)
                            .ok_or_else(|| "Unsupported JSON unicode escape.".to_string())?;
                        out.push(ch);
                    }
                    _ => return Err("Invalid JSON escape sequence.".into()),
                },
                0x20..=0x7F => out.push(b as char),
                0x80..=0xFF => {
                    // Preserve UTF-8 multi-byte sequences cleanly.
                    let start = self.pos - 1;
                    let width = if b & 0xE0 == 0xC0 {
                        2
                    } else if b & 0xF0 == 0xE0 {
                        3
                    } else if b & 0xF8 == 0xF0 {
                        4
                    } else {
                        return Err("Invalid UTF-8 in JSON string.".into());
                    };
                    let end = start + width;
                    if end > self.bytes.len() {
                        return Err("Truncated UTF-8 in JSON string.".into());
                    }
                    let s = std::str::from_utf8(&self.bytes[start..end])
                        .map_err(|_| "Invalid UTF-8 in JSON string.".to_string())?;
                    out.push_str(s);
                    self.pos = end;
                }
                _ => return Err("Unescaped control character in JSON string.".into()),
            }
        }
        Err("Unterminated JSON string.".into())
    }

    fn parse_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("Truncated JSON unicode escape.".into());
        }
        let s = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
            .map_err(|_| "Invalid JSON unicode escape.".to_string())?;
        self.pos += 4;
        u16::from_str_radix(s, 16).map_err(|_| "Invalid JSON unicode escape.".into())
    }

    fn parse_u64(&mut self) -> Result<u64, String> {
        let start = self.pos;
        while self.peek().is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Invalid JSON integer.".to_string())?;
        s.parse().map_err(|_| "Invalid JSON integer.".into())
    }
}

fn parse_json(text: &str) -> Result<Json, String> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut parser = Parser {
        bytes: text.as_bytes(),
        pos: 0,
    };
    let val = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err("Trailing content in JSON manifest.".into());
    }
    Ok(val)
}

// --- Pure-Rust FIPS 180-4 SHA-256 ---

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
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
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
            let block: [u8; 64] = data[..64].try_into().unwrap();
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
        for (i, slot) in w.iter_mut().take(16).enumerate() {
            *slot = u32::from_be_bytes([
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
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.h[0] = self.h[0].wrapping_add(a);
        self.h[1] = self.h[1].wrapping_add(b);
        self.h[2] = self.h[2].wrapping_add(c);
        self.h[3] = self.h[3].wrapping_add(d);
        self.h[4] = self.h[4].wrapping_add(e);
        self.h[5] = self.h[5].wrapping_add(f);
        self.h[6] = self.h[6].wrapping_add(g);
        self.h[7] = self.h[7].wrapping_add(h);
    }

    fn finish_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        let pad_len = if self.buf_len <= 56 {
            56 - self.buf_len
        } else {
            120 - self.buf_len
        };
        let zeros = [0u8; 64];
        let mut remaining = pad_len;
        while remaining > 0 {
            let chunk = remaining.min(zeros.len());
            self.update(&zeros[..chunk]);
            remaining -= chunk;
        }
        self.update(&bit_len.to_be_bytes());
        let mut hex = String::with_capacity(64);
        for word in self.h {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{word:08x}");
        }
        hex
    }
}

pub fn sha256_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finish_hex()
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65536];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish_hex())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_MANIFEST: &str = r#"{
        "version": "0.2.1",
        "mpv_build": "20261210-git-afd386480c",
        "x86_64": {
            "exe": "vane-x86_64.exe",
            "exe_sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "exe_size": 671234,
            "zip": "Vane-x86_64.zip",
            "zip_sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "zip_size": 50512345
        },
        "aarch64": {
            "exe": "vane-aarch64.exe",
            "exe_sha256": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "exe_size": 567890,
            "zip": "Vane-aarch64.zip",
            "zip_sha256": "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            "zip_size": 43567890
        }
    }"#;

    #[test]
    fn sha256_matches_fips_vectors() {
        assert_eq!(
            sha256_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_bytes(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn version_parsing_and_comparison() {
        assert_eq!(parse_version("0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("v1.12.3"), Some((1, 12, 3)));
        assert_eq!(parse_version("0.2"), None);
        assert_eq!(parse_version("0.2.0-beta"), None);
        assert!(parse_version("0.2.1").unwrap() > parse_version("0.2.0").unwrap());
        assert!(parse_version("0.10.0").unwrap() > parse_version("0.2.9").unwrap());
    }

    #[test]
    fn manifest_selects_exe_only_when_mpv_matches_and_zip_when_bumped() {
        let manifest = Manifest::parse(SAMPLE_MANIFEST).unwrap();
        let exe_plan = plan_update("0.2.0", "20261210-git-afd386480c", "aarch64", &manifest)
            .unwrap()
            .expect("expected update plan");
        assert_eq!(exe_plan.kind, UpdateKind::ExeOnly);
        assert_eq!(exe_plan.asset_name, "vane-aarch64.exe");
        assert_eq!(
            exe_plan.download_url,
            "https://github.com/Jaynik-S/Vane/releases/download/v0.2.1/vane-aarch64.exe"
        );

        let zip_plan = plan_update("0.2.0", "20261101-git-oldbuild", "x86_64", &manifest)
            .unwrap()
            .expect("expected full zip plan");
        assert_eq!(zip_plan.kind, UpdateKind::FullZip);
        assert_eq!(zip_plan.asset_name, "Vane-x86_64.zip");
        assert_eq!(
            zip_plan.download_url,
            "https://github.com/Jaynik-S/Vane/releases/download/v0.2.1/Vane-x86_64.zip"
        );

        assert_eq!(
            plan_update("0.2.1", "20261210-git-afd386480c", "x86_64", &manifest).unwrap(),
            None
        );
        assert_eq!(
            plan_update("0.3.0", "20261210-git-afd386480c", "x86_64", &manifest).unwrap(),
            None
        );
    }

    #[test]
    fn manifest_rejects_traversal_and_bad_hashes() {
        let bad_name = SAMPLE_MANIFEST.replace("vane-x86_64.exe", "../evil.exe");
        assert!(Manifest::parse(&bad_name).is_err());

        let bad_hash = SAMPLE_MANIFEST.replace(
            "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "not-a-hash",
        );
        assert!(Manifest::parse(&bad_hash).is_err());
    }

    #[test]
    fn swap_and_cleanup_work_safely() {
        let dir = env::temp_dir().join(format!("vane-update-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let target = dir.join("vane.exe");
        let staged = dir.join("vane.exe.update-1");
        let backup = dir.join("vane.exe.old-1");
        fs::write(&target, b"old-bin").unwrap();
        fs::write(&staged, b"new-bin").unwrap();

        swap_file(&target, &staged, &backup).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new-bin");
        assert_eq!(fs::read(&backup).unwrap(), b"old-bin");
        assert!(!staged.exists());

        let dll_old = dir.join("libmpv-2.dll.old-1");
        let staging_dir = dir.join(".vane-update-1");
        fs::write(&dll_old, b"old-dll").unwrap();
        fs::create_dir_all(&staging_dir).unwrap();
        fs::write(staging_dir.join("tmp"), b"x").unwrap();

        cleanup_old_files_in(&dir);
        assert!(target.exists());
        assert!(!backup.exists());
        assert!(!dll_old.exists());
        assert!(!staging_dir.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
