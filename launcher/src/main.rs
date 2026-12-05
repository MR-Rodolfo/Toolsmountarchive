// Lanzador de Toolsmountarchive.
//
// La app real necesita libstdc++-6.dll y libwinpthread-1.dll ANTES de arrancar (Windows las busca
// al cargar el .exe), asi que no pueden extraerse desde la propia app. Este lanzador no depende de
// ninguna DLL: al abrirlo extrae la app + DLL en la carpeta oculta ".config" (junto al .exe),
// ejecuta la app con la misma interfaz de siempre y, al cerrarla, borra la carpeta.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Lo genera compilador/compilar.ps1 (APP y DLLS con include_bytes!).
mod payload;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use std::{env, fs, io, thread};

const CARPETA: &str = ".config";
const APP: &str = "toolsmountarchive-app.exe";

#[cfg(windows)]
mod win {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    #[link(name = "kernel32")]
    extern "system" {
        fn SetFileAttributesW(name: *const u16, attrs: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(hwnd: isize, text: *const u16, caption: *const u16, kind: u32) -> i32;
    }

    // Marca la carpeta como oculta (FILE_ATTRIBUTE_HIDDEN).
    pub fn hide(p: &Path) {
        let w: Vec<u16> = p.as_os_str().encode_wide().chain(Some(0)).collect();
        unsafe { SetFileAttributesW(w.as_ptr(), 0x2); }
    }

    pub fn error(msg: &str) {
        let t: Vec<u16> = msg.encode_utf16().chain(Some(0)).collect();
        let c: Vec<u16> = "Toolsmountarchive".encode_utf16().chain(Some(0)).collect();
        unsafe { MessageBoxW(0, t.as_ptr(), c.as_ptr(), 0x10); }
    }
}

#[cfg(not(windows))]
mod win {
    use std::path::Path;
    pub fn hide(_: &Path) {}
    pub fn error(msg: &str) { eprintln!("{msg}"); }
}

fn main() {
    if let Err(e) = run() {
        win::error(&format!("No se pudo iniciar Toolsmountarchive:\n{e}"));
        std::process::exit(1);
    }
}

// Carpeta de trabajo: ".config" junto al .exe; si no se puede escribir ahi, una en %TEMP%.
fn work_dir(exe_dir: &Path) -> io::Result<PathBuf> {
    let aqui = exe_dir.join(CARPETA);
    let _ = fs::remove_dir_all(&aqui); // restos de una ejecucion anterior que se cerro mal
    if fs::create_dir_all(&aqui).is_ok() {
        return Ok(aqui);
    }
    let tmp = env::temp_dir().join(format!("{CARPETA}-tma-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    Ok(tmp)
}

// Si el archivo no se puede escribir pero ya existe (otra instancia lo esta usando), se reutiliza.
fn write(p: &Path, data: &[u8]) -> io::Result<()> {
    match fs::write(p, data) {
        Ok(()) => Ok(()),
        Err(e) => if p.exists() { Ok(()) } else { Err(e) },
    }
}

fn cleanup(d: &Path) {
    for _ in 0..40 {
        if fs::remove_dir_all(d).is_ok() || !d.exists() { return; }
        thread::sleep(Duration::from_millis(150)); // antivirus u otro proceso aun lo tiene abierto
    }
}

fn run() -> io::Result<()> {
    let exe = env::current_exe()?;
    let exe_dir = exe.parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."));
    let work = work_dir(&exe_dir)?;
    win::hide(&work);

    let r = (|| -> io::Result<()> {
        write(&work.join(APP), payload::APP)?;
        for (name, data) in payload::DLLS {
            write(&work.join(name), data)?;
        }
        let mut child = Command::new(work.join(APP)).args(env::args_os().skip(1)).spawn()?;
        child.wait()?;
        Ok(())
    })();

    cleanup(&work);
    r
}
