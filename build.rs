#[path = "src/icon.rs"]
mod icon;

use std::{env, fs, path::PathBuf};

fn make_ico(n: u32) -> Vec<u8> {
    let rgba = icon::rgba(n);
    let mask = (n / 8) * n;
    let img = 40 + n * n * 4 + mask;
    let mut d: Vec<u8> = vec![0, 0, 1, 0, 1, 0];
    d.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
    d.extend(img.to_le_bytes());
    d.extend(22u32.to_le_bytes());
    d.extend(40u32.to_le_bytes());
    d.extend(n.to_le_bytes());
    d.extend((n * 2).to_le_bytes());
    d.extend([1, 0, 32, 0]);
    d.extend(0u32.to_le_bytes());
    d.extend((n * n * 4 + mask).to_le_bytes());
    d.extend([0u8; 16]);
    for y in (0..n).rev() {
        for x in 0..n {
            let i = ((y * n + x) * 4) as usize;
            d.extend([rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    d.extend(vec![0u8; mask as usize]);
    d
}

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.ico");
    fs::write(&out, make_ico(64)).unwrap();
    let mut res = winres::WindowsResource::new();
    res.set_icon(out.to_str().unwrap());
    res.set("ProductName", "Toolsmountarchive");
    res.set("FileDescription", "Toolsmountarchive - ISO, RAR, ZIP, 7Z");
    res.set("CompanyName", "xyvenqorix");
    if let Err(e) = res.compile() {
        println!("cargo:warning=No se pudo incrustar el icono: {e}");
    }
}
