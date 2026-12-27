use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=Kotoha.rc");
    println!("cargo:rerun-if-changed=Kotoha.ico");
    println!("cargo:rerun-if-env-changed=WINDRES");
    println!("cargo:rerun-if-env-changed=KOTOHA_SETTINGS_SHA256");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let resource = out.join(if msvc { "Kotoha.res" } else { "Kotoha.o" });
    let result = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&resource)
            .arg("Kotoha.rc")
            .status()
    } else {
        let tool = env::var("WINDRES").unwrap_or_else(|_| {
            if cfg!(windows) {
                "windres".into()
            } else {
                let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
                format!("{arch}-w64-mingw32-windres")
            }
        });
        Command::new(tool)
            .args(["-i", "Kotoha.rc", "-O", "coff", "-o"])
            .arg(&resource)
            .status()
    };
    match result {
        Ok(status) if status.success() => {
            println!("cargo:rustc-link-arg-bin=Kotoha={}", resource.display())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("cargo:warning=Resource compiler unavailable, omitting Explorer icon")
        }
        other => panic!("Could not compile Kotoha.rc: {other:?}"),
    }
}
