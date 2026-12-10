use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let icon = out.join("lilypad.ico");
    let mut ico = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
    ico.extend(4264u32.to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    for field in [40u32, 32, 64, 0x0020_0001, 0, 4096, 0, 0, 0, 0] {
        ico.extend(field.to_le_bytes());
    }
    for y in (0..32).rev() {
        for x in 0..32 {
            let mut inside = 0;
            for sy in 0..4 {
                for sx in 0..4 {
                    let dx = x as f32 + (sx as f32 + 0.5) / 4.0 - 16.0;
                    let dy = y as f32 + (sy as f32 + 0.5) / 4.0 - 17.0;
                    if dx * dx / 190.0 + dy * dy / 153.0 <= 1.0 && !(dy < 0.0 && dx < -dy * 0.67 && dx > dy * 0.39) {
                        inside += 1;
                    }
                }
            }
            let vein = x > 12 && x < 20 && y > 16 && (x - 16_i32).abs() * 2 < (y - 14);
            let color = if vein { [137, 171, 130] } else if x < 16 { [112, 150, 103] } else { [124, 160, 115] };
            ico.extend([color[0], color[1], color[2], (inside * 255 / 16) as u8]);
        }
    }
    ico.extend([0; 128]);
    fs::write(&icon, ico).unwrap();
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    let script = out.join("lilypad.rc");
    let resource = out.join("lilypad.res");
    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("assets/windows.manifest");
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
