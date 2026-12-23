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

fn main() {
    println!("cargo:rerun-if-changed=assets/vane.rc");
    println!("cargo:rerun-if-changed=assets/vane.ico");
    println!("cargo:rerun-if-changed=scripts/Get-Mpv.ps1");
    let mpv_build = mpv_build_id().expect("Could not determine libmpv build ID from scripts/Get-Mpv.ps1");
    println!("cargo:rustc-env=VANE_MPV_BUILD={mpv_build}");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let obj = out.join(if msvc { "vane.res" } else { "vane.o" });
    let status = if msvc {
        Command::new("rc.exe")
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
    match status {
        Err(e) if e.kind() == ErrorKind::NotFound => println!(
            "cargo:warning=No Windows resource compiler on PATH. Building without icon or file metadata."
        ),
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bin=vane={}", obj.display()),
        _ => panic!("Could not compile Windows resources: {status:?}"),
    }
}
