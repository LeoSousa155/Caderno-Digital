use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_rc_exe() -> PathBuf {
    let kits_bin = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(&kits_bin) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        versions.sort();
        versions.reverse();
        let arch_dir = if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("aarch64") {
            "arm64"
        } else {
            "x64"
        };
        for ver in versions {
            let candidate = ver.join(arch_dir).join("rc.exe");
            if candidate.exists() {
                return candidate;
            }
            let x64_fallback = ver.join("x64").join("rc.exe");
            if x64_fallback.exists() {
                return x64_fallback;
            }
        }
    }
    PathBuf::from("rc.exe")
}

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-env-changed=CADERNO_APP_VERSION");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
        let res_path = out_dir.join("app.res");
        let rc_exe = find_rc_exe();
        let status = Command::new(&rc_exe)
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg("assets/app.rc")
            .status()
            .unwrap_or_else(|e| panic!("Falha ao executar {:?}: {e}", rc_exe));

        assert!(status.success(), "rc.exe falhou ao compilar assets/app.rc");
        println!("cargo:rustc-link-arg-bins={}", res_path.display());
    }
}
