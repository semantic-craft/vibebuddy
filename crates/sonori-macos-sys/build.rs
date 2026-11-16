use std::{env, path::Path, path::PathBuf, process::Command};

fn compile_objc(source: &str, out_dir: &Path, target: &str) -> PathBuf {
    let stem = Path::new(source)
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("native source filename");
    let object = out_dir.join(format!("{stem}.o"));
    assert!(
        Command::new("clang")
            .args([
                "-O2",
                "-fobjc-arc",
                "-fblocks",
                "-target",
                target,
                "-c",
                source,
                "-o",
            ])
            .arg(&object)
            .status()
            .expect("system clang unavailable")
            .success(),
        "native compilation failed for {source}"
    );
    object
}

fn main() {
    for path in [
        "native/speech.m",
        "native/speech.h",
        "native/audio_player.m",
        "native/audio_player.h",
        "native/network.m",
        "native/network.h",
        "native/fsevents.m",
        "native/fsevents.h",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let archive = out.join("libsonori_speech.a");
    let target = env::var("TARGET").unwrap();
    let arch = target.split('-').next().unwrap();
    let target = format!(
        "{}-apple-macos14.0",
        if arch == "aarch64" { "arm64" } else { arch }
    );
    let objects = [
        compile_objc("native/speech.m", &out, &target),
        compile_objc("native/audio_player.m", &out, &target),
        compile_objc("native/network.m", &out, &target),
        compile_objc("native/fsevents.m", &out, &target),
    ];
    let _ = std::fs::remove_file(&archive);
    let mut ar = Command::new("ar");
    ar.arg("rcs").arg(&archive);
    for object in &objects {
        ar.arg(object);
    }
    assert!(
        ar.status().expect("system ar unavailable").success(),
        "native archive failed"
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=sonori_speech");
    println!("cargo:rustc-link-lib=framework=AVFoundation");
    println!("cargo:rustc-link-lib=framework=CoreServices");
    println!("cargo:rustc-link-lib=framework=CoreFoundation");
}
