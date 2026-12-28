use std::{env, path::PathBuf, process::Command};

// icon, manifest and version go in through rc.exe from the Windows SDK
fn main() {
    println!("cargo:rerun-if-changed=assets");
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.res");
    let mut found: Vec<PathBuf> = std::fs::read_dir("C:/Program Files (x86)/Windows Kits/10/bin")
        .map(|d| d.flatten().map(|e| e.path().join("x64/rc.exe")).filter(|p| p.exists()).collect())
        .unwrap_or_default();
    found.sort();
    let done = found.last().is_some_and(|rc| Command::new(rc).current_dir("assets").args(["/nologo", "/fo"]).arg(&out).arg("app.rc").status().is_ok_and(|s| s.success()));
    if done {
        println!("cargo:rustc-link-arg-bins={}", out.display());
    } else {
        println!("cargo:warning=rc.exe not found, building without an icon");
    }
}
