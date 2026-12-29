use std::{env, fs, path::PathBuf, process::Command};

fn rc_path() -> PathBuf {
    // Cargo may run outside a Visual Studio developer shell.
    if let Some(root) = env::var_os("ProgramFiles(x86)") {
        let bin = PathBuf::from(root).join("Windows Kits/10/bin");
        let host = env::var("HOST").unwrap();
        let arch = if host.starts_with("aarch64") {
            "arm64"
        } else if host.starts_with("x86_64") {
            "x64"
        } else {
            "x86"
        };
        if let Ok(versions) = fs::read_dir(bin) {
            if let Some(rc) = versions
                .flatten()
                .map(|d| d.path().join(arch).join("rc.exe"))
                .filter(|p| p.is_file())
                .max()
            {
                return rc;
            }
        }
    }
    "rc.exe".into()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";

    let compiler = env::var_os("RC").map(PathBuf::from).unwrap_or_else(|| {
        if msvc {
            rc_path()
        } else {
            let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
            format!("{arch}-w64-mingw32-windres").into()
        }
    });
    let bin = "echo";
    let res = out.join(format!("{bin}.{}", if msvc { "res" } else { "o" }));
    let mut cmd = Command::new(&compiler);
    if msvc {
        cmd.args(["/nologo", "/fo"]).arg(&res).arg("assets/app.rc");
    } else {
        cmd.args(["-i", "assets/app.rc", "-O", "coff", "-o"])
            .arg(&res);
    }
    assert!(
        cmd.status()
            .expect("Set RC to the Windows resource compiler path")
            .success(),
        "Icon compilation failed"
    );
    println!("cargo:rustc-link-arg-bin={bin}={}", res.display());
}
