// Incrusta el mismo icono que la app en el lanzador (MinGW: windres).
#[path = "../src/icon.rs"]
mod icon;

use std::{env, fs, path::PathBuf, process::Command};

fn bmp_image(n: u32) -> Vec<u8> {
    let rgba = icon::rgba(n);
    let mask = (n / 8) * n;
    let mut d: Vec<u8> = vec![];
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

fn make_ico() -> Vec<u8> {
    let sizes = [16u32, 32, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = sizes.iter().map(|&s| bmp_image(s)).collect();
    let mut d: Vec<u8> = vec![0, 0, 1, 0];
    d.extend((sizes.len() as u16).to_le_bytes());
    let mut off = 6 + 16 * sizes.len() as u32;
    for (i, &s) in sizes.iter().enumerate() {
        d.extend([s as u8, s as u8, 0, 0, 1, 0, 32, 0]);
        d.extend((images[i].len() as u32).to_le_bytes());
        d.extend(off.to_le_bytes());
        off += images[i].len() as u32;
    }
    for im in images {
        d.extend(im);
    }
    d
}

fn main() {
    println!("cargo:rerun-if-changed=../src/icon.rs");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/payload.rs");
    println!("cargo:rerun-if-changed=payload");
    if env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "windows" {
        return;
    }
    if env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default() != "gnu" {
        println!("cargo:warning=Icono del .exe solo se incrusta con el target GNU (MinGW).");
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(out.join("app.ico"), make_ico()).unwrap();
    let rc = "1 ICON \"app.ico\"\n\
1 VERSIONINFO\n\
FILEVERSION 2,2,0,0\n\
PRODUCTVERSION 2,2,0,0\n\
BEGIN\n\
  BLOCK \"StringFileInfo\"\n\
  BEGIN\n\
    BLOCK \"040904B0\"\n\
    BEGIN\n\
      VALUE \"ProductName\", \"Toolsmountarchive\"\n\
      VALUE \"FileDescription\", \"Toolsmountarchive - ISO, RAR, ZIP, 7Z\"\n\
      VALUE \"CompanyName\", \"xyvenqorix\"\n\
      VALUE \"FileVersion\", \"2.2.0\"\n\
    END\n\
  END\n\
  BLOCK \"VarFileInfo\"\n\
  BEGIN\n\
    VALUE \"Translation\", 0x409, 1200\n\
  END\n\
END\n";
    fs::write(out.join("app.rc"), rc).unwrap();
    let status = Command::new("windres")
        .current_dir(&out)
        .args(["app.rc", "-O", "coff", "-o", "app_res.o"])
        .status()
        .expect("No se encontro 'windres'. Revisa que C:\\msys64\\mingw64\\bin este en el PATH.");
    if !status.success() {
        panic!("windres fallo al crear el recurso del icono");
    }
    println!("cargo:rustc-link-arg-bins={}", out.join("app_res.o").display());
}
