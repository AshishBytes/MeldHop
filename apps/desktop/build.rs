use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=meldhop.rc");
    println!("cargo:rerun-if-changed=../../assets/meldhop.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let res_obj = out_dir.join("meldhop_res.o");
    let target_arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let icon_src = manifest_dir
        .join("..")
        .join("..")
        .join("assets")
        .join("meldhop.ico");
    std::fs::copy(&icon_src, out_dir.join("icon.ico")).expect("copy icon.ico");
    let rc_path = out_dir.join("meldhop_gen.rc");
    std::fs::copy(manifest_dir.join("meldhop.rc"), &rc_path).expect("copy meldhop.rc");

    let mut candidates: Vec<&str> = match target_arch.as_str() {
        "aarch64" => vec!["aarch64-w64-mingw32-windres", "llvm-windres", "windres"],
        _ => vec!["x86_64-w64-mingw32-windres", "llvm-windres", "windres"],
    };
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        candidates.insert(0, "llvm-rc");
    }

    for tool in candidates {
        let ok = if tool == "llvm-rc" {
            let res_file = out_dir.join("meldhop.res");
            Command::new(tool)
                .current_dir(&out_dir)
                .args(["/FO", "meldhop.res", "meldhop_gen.rc"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
                .then(|| {
                    println!(
                        "cargo:rustc-link-arg-bin=meldhop-desktop={}",
                        res_file.display()
                    );
                })
                .is_some()
        } else {
            Command::new(tool)
                .current_dir(&out_dir)
                .args(["-i", "meldhop_gen.rc", "-o", "meldhop_res.o", "-O", "coff"])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
                .then(|| {
                    println!(
                        "cargo:rustc-link-arg-bin=meldhop-desktop={}",
                        res_obj.display()
                    );
                })
                .is_some()
        };
        if ok {
            return;
        }
    }
    println!("cargo:warning=No Windows resource compiler found; skipping VERSIONINFO embed");
}
