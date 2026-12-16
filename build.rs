//! Use the platform resource compiler when available, without a build dependency.
use std::{env, io::ErrorKind, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/kite.rc");
    println!("cargo:rerun-if-changed=assets/kite.ico");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    let obj = out.join(if msvc { "kite.res" } else { "kite.o" });
    let status = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&obj)
            .arg("assets/kite.rc")
            .status()
    } else {
        Command::new(format!("{arch}-w64-mingw32-windres"))
            .args(["-i", "assets/kite.rc", "-O", "coff", "-o"])
            .arg(&obj)
            .status()
    };
    match status {
        Err(e) if e.kind() == ErrorKind::NotFound => println!(
            "cargo:warning=No Windows resource compiler on PATH. Building without icon or file metadata."
        ),
        Ok(s) if s.success() => println!("cargo:rustc-link-arg-bin=kite={}", obj.display()),
        _ => panic!("Could not compile Windows resources: {status:?}"),
    }
}
