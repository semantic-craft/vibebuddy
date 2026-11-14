use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=native/speech.m");
    println!("cargo:rerun-if-changed=native/speech.h");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let object = out.join("speech.o");
    let archive = out.join("libsonori_speech.a");
    let target = env::var("TARGET").unwrap();
    let arch = target.split('-').next().unwrap();
    let target = format!(
        "{}-apple-macos14.0",
        if arch == "aarch64" { "arm64" } else { arch }
    );
    assert!(
        Command::new("clang")
            .args([
                "-fobjc-arc",
                "-fblocks",
                "-target",
                &target,
                "-c",
                "native/speech.m",
                "-o"
            ])
            .arg(&object)
            .status()
            .expect("system clang unavailable")
            .success(),
        "native speech compilation failed"
    );
    assert!(
        Command::new("ar")
            .arg("rcs")
            .arg(&archive)
            .arg(&object)
            .status()
            .expect("system ar unavailable")
            .success(),
        "native speech archive failed"
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=sonori_speech");
}
