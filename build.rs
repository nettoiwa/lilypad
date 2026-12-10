use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/lilypad.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let assets = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets");
    let icon = assets.join("lilypad.ico");
    let manifest = assets.join("windows.manifest");
    let script = out.join("lilypad.rc");
    let resource = out.join("lilypad.res");
    fs::write(&script, format!("1 ICON \"{}\"\n1 24 \"{}\"\n",
        icon.display().to_string().replace('\\', "/"), manifest.display().to_string().replace('\\', "/"))).unwrap();
    let sdk_tool = env::var_os("WindowsSdkVerBinPath")
        .map(PathBuf::from)
        .map(|path| path.join("x64/rc.exe"))
        .filter(|path| path.is_file())
        .or_else(|| {
            let kits = PathBuf::from(env::var_os("ProgramFiles(x86)")?).join("Windows Kits/10/bin");
            fs::read_dir(kits).ok()?.flatten().map(|dir| dir.path().join("x64/rc.exe"))
                .filter(|path| path.is_file()).max()
        })
        .unwrap_or_else(|| PathBuf::from("rc.exe"));
    let status = Command::new(sdk_tool).arg("/nologo").arg("/fo").arg(&resource).arg(script).status()
        .expect("Windows SDK resource compiler is required");
    assert!(status.success(), "Could not compile the lilypad icon");
    println!("cargo:rustc-link-arg=/MANIFEST:NO");
    println!("cargo:rustc-link-arg={}", resource.display());
}
