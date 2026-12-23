//! Use the platform resource compiler when available, without a build dependency.
use std::{env, fs, io::ErrorKind, path::PathBuf, process::Command};

fn mpv_build_id() -> Option<String> {
    if let Ok(v) = env::var("VANE_MPV_BUILD") {
        let trimmed = v.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let script = fs::read_to_string("scripts/Get-Mpv.ps1").ok()?;
    let marker = "mpv-dev-$Arch-";
    let start = script.find(marker)? + marker.len();
    let rest = &script[start..];
    let end = rest.find(".7z")?;
    let id = rest[..end].trim();
    (!id.is_empty()).then(|| id.to_string())
}

fn find_msvc_rc(arch: &str) -> PathBuf {
    // Prefer rc.exe on PATH when already inside a Developer Prompt.
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return PathBuf::from("rc.exe");
    }
    let sdk_arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        "x86" => "x86",
        other => other,
    };
    let mut best: Option<(Vec<u64>, PathBuf)> = None;
    for env_key in ["ProgramFiles(x86)", "ProgramFiles"] {
        let Some(base) = env::var_os(env_key) else {
            continue;
        };
        let bin = PathBuf::from(base).join("Windows Kits").join("10").join("bin");
        let Ok(entries) = fs::read_dir(bin) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let ver_str = name.to_string_lossy();
            let parts: Vec<u64> = ver_str
                .split('.')
                .filter_map(|p| p.parse::<u64>().ok())
                .collect();
            if parts.len() < 3 {
                continue;
            }
            for sub in [sdk_arch, "x64", "x86"] {
                let candidate = entry.path().join(sub).join("rc.exe");
                if candidate.is_file() {
                    if best.as_ref().is_none_or(|(b, _)| parts > *b) {
                        best = Some((parts, candidate));
                    }
                    break;
                }
            }
        }
    }
    best.map(|(_, p)| p)
        .unwrap_or_else(|| PathBuf::from("rc.exe"))
}

fn main() {
    println!("cargo:rerun-if-changed=assets/vane.rc");
    println!("cargo:rerun-if-changed=assets/vane.ico");
    println!("cargo:rerun-if-changed=scripts/Get-Mpv.ps1");
    let mpv_build =
        mpv_build_id().expect("Could not determine libmpv build ID from scripts/Get-Mpv.ps1");
    println!("cargo:rustc-env=VANE_MPV_BUILD={mpv_build}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let obj = out.join(if msvc { "vane.res" } else { "vane.o" });
    let status = if msvc {
        let rc = find_msvc_rc(&arch);
        Command::new(rc)
            .args(["/nologo", "/fo"])
            .arg(&obj)
            .arg("assets/vane.rc")
            .status()
    } else {
        Command::new(format!("{arch}-w64-mingw32-windres"))
            .args(["-i", "assets/vane.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status()
    };
    let require_resources = env::var("VANE_REQUIRE_RESOURCES").is_ok_and(|v| v == "1");
    match status {
        Err(e) if e.kind() == ErrorKind::NotFound && !require_resources => println!(
            "cargo:warning=No Windows resource compiler on PATH. Building without icon or file metadata."
        ),
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bin=vane={}", obj.display()),
        _ => panic!("Could not compile Windows resources: {status:?}"),
    }
}
