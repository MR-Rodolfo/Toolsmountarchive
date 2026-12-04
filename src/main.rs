#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod icon;

use eframe::egui;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use zip::write::SimpleFileOptions;

const APP_NAME: &str = "Toolsmountarchive";
const VERSION: &str = "2.0.0";
const DEV: &str = "xyvenqorix";
// Pon aqui tu numero de telefono (o dejalo asi y usa GitHub).
const PHONE: &str = "(agrega tu telefono en src/main.rs)";
const GITHUB: &str = "https://github.com/MR-Rodolfo";
const REPO: &str = "https://github.com/MR-Rodolfo/Toolsmountarchive";
const URL_UTORTMENT: &str =
    "https://github.com/MR-Rodolfo/utortment/releases/download/Utortment010/utortment.zip";
const URL_VIKING: &str = "https://github.com/MR-Rodolfo/vikingfileDownloadManager/releases/download/vikingfileDownloadManager3.0/viking-download-manager.exe";

#[derive(Clone, Copy, PartialEq)]
enum Kind { Zip, SevenZ, Rar, Iso, Other }
impl Kind {
    fn of(p: &Path) -> Kind {
        match p.extension().and_then(|e| e.to_str()).map(|e| e.to_lowercase()).as_deref() {
            Some("zip") => Kind::Zip,
            Some("7z") => Kind::SevenZ,
            Some("rar") => Kind::Rar,
            Some("iso") => Kind::Iso,
            _ => Kind::Other,
        }
    }
    fn label(self) -> &'static str {
        match self { Kind::Zip => "ZIP", Kind::SevenZ => "7Z", Kind::Rar => "RAR", Kind::Iso => "ISO", Kind::Other => "Archivo" }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Tab { Archive, Compress, About }
enum Act { Open, Extract, Mount, Unmount, AddFiles, AddDir, Clear, Compress }

fn run(c: &mut Command) -> io::Result<std::process::Output> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c.output()
}

fn open_url(u: &str) {
    let _ = run(Command::new("cmd").args(["/C", "start", "", u]));
}

fn human(b: u64) -> String {
    let mut v = b as f64;
    for u in ["B", "KB", "MB", "GB", "TB"] {
        if v < 1024.0 { return format!("{:.1} {u}", v); }
        v /= 1024.0;
    }
    format!("{:.1} PB", v)
}

fn find_7z() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            let p = d.join("7z.exe");
            if p.exists() { return Some(p); }
        }
    }
    for p in [r"C:\Program Files\7-Zip\7z.exe", r"C:\Program Files (x86)\7-Zip\7z.exe"] {
        if Path::new(p).exists() { return Some(p.into()); }
    }
    if run(Command::new("7z").arg("i")).is_ok() { return Some("7z".into()); }
    None
}

fn find_unrar() -> Option<PathBuf> {
    for p in [r"C:\Program Files\WinRAR\UnRAR.exe", r"C:\Program Files (x86)\WinRAR\UnRAR.exe"] {
        if Path::new(p).exists() { return Some(p.into()); }
    }
    None
}

const NEED7Z: &str = "Para RAR/ISO instala 7-Zip (o pon 7z.exe y 7z.dll junto a este programa).";

fn list(path: &Path, kind: Kind) -> Result<Vec<(String, u64)>, String> {
    match kind {
        Kind::Zip => {
            let mut a = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            let mut v = vec![];
            for i in 0..a.len() {
                let f = a.by_index(i).map_err(|e| e.to_string())?;
                v.push((f.name().to_string(), f.size()));
            }
            Ok(v)
        }
        Kind::SevenZ => {
            let r = sevenz_rust::SevenZReader::open(path, sevenz_rust::Password::empty()).map_err(|e| e.to_string())?;
            Ok(r.archive().files.iter().map(|f| (f.name().to_string(), f.size())).collect())
        }
        _ => {
            let z = find_7z().ok_or(NEED7Z)?;
            let o = run(Command::new(&z).args(["l", "-slt", "-ba"]).arg(path)).map_err(|e| e.to_string())?;
            let txt = String::from_utf8_lossy(&o.stdout);
            let (mut v, mut name, mut size) = (vec![], None::<String>, 0u64);
            for l in txt.lines() {
                if let Some(n) = l.strip_prefix("Path = ") {
                    if let Some(p) = name.take() { v.push((p, size)); }
                    name = Some(n.to_string());
                    size = 0;
                } else if let Some(s) = l.strip_prefix("Size = ") {
                    size = s.trim().parse().unwrap_or(0);
                } else if l.starts_with("Folder = +") {
                    if let Some(n) = &mut name { n.push('/'); }
                }
            }
            if let Some(p) = name { v.push((p, size)); }
            Ok(v)
        }
    }
}

fn extract(path: &Path, kind: Kind, dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    match kind {
        Kind::Zip => {
            let mut a = zip::ZipArchive::new(File::open(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            a.extract(dest).map_err(|e| e.to_string())
        }
        Kind::SevenZ => sevenz_rust::decompress_file(path, dest).map_err(|e| e.to_string()),
        _ => {
            if let Some(z) = find_7z() {
                let o = run(Command::new(z).args(["x", "-y"]).arg(format!("-o{}", dest.display())).arg(path)).map_err(|e| e.to_string())?;
                if o.status.success() { return Ok(()); }
                return Err(String::from_utf8_lossy(&o.stdout).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("fallo 7z").to_string());
            }
            if kind == Kind::Rar {
                if let Some(u) = find_unrar() {
                    let o = run(Command::new(u).args(["x", "-y", "-o+"]).arg(path).arg(format!("{}\\", dest.display()))).map_err(|e| e.to_string())?;
                    return if o.status.success() { Ok(()) } else { Err("UnRAR fallo".into()) };
                }
            }
            Err(NEED7Z.into())
        }
    }
}

fn ps(script: &str) -> Result<String, String> {
    let o = run(Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])).map_err(|e| e.to_string())?;
    if o.status.success() { Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()) }
    else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

fn mount(p: &Path) -> Result<String, String> {
    let q = p.display().to_string().replace('\'', "''");
    let letter = ps(&format!("(Mount-DiskImage -ImagePath '{q}' -PassThru | Get-Volume).DriveLetter"))?;
    if !letter.is_empty() { let _ = Command::new("explorer").arg(format!("{}:\\", letter)).spawn(); }
    Ok(format!("ISO montada en la unidad {letter}:"))
}

fn unmount(p: &Path) -> Result<String, String> {
    let q = p.display().to_string().replace('\'', "''");
    ps(&format!("Dismount-DiskImage -ImagePath '{q}'"))?;
    Ok("ISO desmontada".into())
}

fn add_zip(w: &mut zip::ZipWriter<File>, base: &Path, p: &Path, o: SimpleFileOptions) -> io::Result<()> {
    let name = p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/");
    if p.is_dir() {
        if !name.is_empty() { w.add_directory(format!("{name}/"), o)?; }
        for e in fs::read_dir(p)? { add_zip(w, base, &e?.path(), o)?; }
    } else {
        w.start_file(name, o)?;
        io::copy(&mut File::open(p)?, w)?;
    }
    Ok(())
}

fn compress(src: &[PathBuf], dest: &Path, sevenz: bool) -> Result<(), String> {
    if sevenz {
        // 7Z (LZMA2): el menor tamano
        let mut w = sevenz_rust::SevenZWriter::create(dest).map_err(|e| e.to_string())?;
        for s in src { w.push_source_path(s, |_| true).map_err(|e| e.to_string())?; }
        w.finish().map_err(|e| e.to_string())?;
    } else {
        let mut w = zip::ZipWriter::new(File::create(dest).map_err(|e| e.to_string())?);
        let o = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(9));
        for s in src {
            let base = s.parent().unwrap_or(Path::new(""));
            add_zip(&mut w, base, s, o).map_err(|e| e.to_string())?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    Ok(())
}

struct App {
    tab: Tab,
    file: Option<PathBuf>,
    kind: Kind,
    entries: Vec<(String, u64)>,
    filter: String,
    sources: Vec<PathBuf>,
    use7z: bool,
    status: Arc<Mutex<String>>,
    busy: Arc<AtomicBool>,
}

impl App {
    fn new() -> Self {
        App { tab: Tab::Archive, file: None, kind: Kind::Other, entries: vec![], filter: String::new(), sources: vec![], use7z: true,
              status: Arc::new(Mutex::new("Listo. Arrastra un ISO, RAR, ZIP o 7Z a la ventana.".into())), busy: Arc::new(AtomicBool::new(false)) }
    }
    fn set(&self, s: impl Into<String>) { *self.status.lock().unwrap() = s.into(); }
    fn open_file(&mut self, p: PathBuf) {
        self.kind = Kind::of(&p);
        self.filter.clear();
        match list(&p, self.kind) {
            Ok(v) => { self.set(format!("{} abierto: {} elementos", self.kind.label(), v.len())); self.entries = v; }
            Err(e) => { self.entries.clear(); self.set(format!("No se pudo listar: {e}")); }
        }
        self.file = Some(p);
    }
    fn spawn<F: FnOnce() -> Result<String, String> + Send + 'static>(&self, ctx: &egui::Context, f: F) {
        let (st, busy, ctx) = (self.status.clone(), self.busy.clone(), ctx.clone());
        busy.store(true, Ordering::SeqCst);
        self.set("Trabajando...");
        std::thread::spawn(move || {
            let r = f();
            *st.lock().unwrap() = match r { Ok(s) => s, Err(e) => format!("Error: {e}") };
            busy.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(p) = f.path {
                if self.tab == Tab::Compress { if !self.sources.contains(&p) { self.sources.push(p); } }
                else { self.tab = Tab::Archive; self.open_file(p); }
            }
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let busy = self.busy.load(Ordering::SeqCst);
        if busy { ctx.request_repaint_after(std::time::Duration::from_millis(200)); }
        let mut act: Option<Act> = None;

        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading(format!("{APP_NAME} {VERSION}"));
                ui.separator();
                ui.selectable_value(&mut self.tab, Tab::Archive, "Abrir / Extraer / Montar");
                ui.selectable_value(&mut self.tab, Tab::Compress, "Comprimir");
                ui.selectable_value(&mut self.tab, Tab::About, "Desarrollador");
            });
        });
        egui::TopBottomPanel::bottom("st").show(ctx, |ui| { ui.label(self.status.lock().unwrap().clone()); });

        egui::CentralPanel::default().show(ctx, |ui| {
            if hovering { ui.colored_label(egui::Color32::LIGHT_BLUE, ">>> Suelta el archivo aqui <<<"); }
            match self.tab {
                Tab::Archive => {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, egui::Button::new("Abrir archivo...")).clicked() { act = Some(Act::Open); }
                        if self.file.is_some() {
                            if ui.add_enabled(!busy, egui::Button::new("Descomprimir")).clicked() { act = Some(Act::Extract); }
                            if self.kind == Kind::Iso {
                                if ui.add_enabled(!busy, egui::Button::new("Montar ISO")).clicked() { act = Some(Act::Mount); }
                                if ui.add_enabled(!busy, egui::Button::new("Desmontar")).clicked() { act = Some(Act::Unmount); }
                            }
                        }
                    });
                    ui.label(match &self.file {
                        Some(p) => format!("{}  [{}]", p.display(), self.kind.label()),
                        None => "Arrastra aqui un ISO, RAR, ZIP o 7Z".to_string(),
                    });
                    ui.separator();
                    ui.horizontal(|ui| { ui.label("Buscar:"); ui.text_edit_singleline(&mut self.filter); });
                    let q = self.filter.to_lowercase();
                    let items: Vec<&(String, u64)> = self.entries.iter().filter(|e| q.is_empty() || e.0.to_lowercase().contains(&q)).collect();
                    ui.label(format!("{} elementos", items.len()));
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 18.0, items.len(), |ui, range| {
                        for i in range {
                            let e = items[i];
                            ui.horizontal(|ui| {
                                ui.label(&e.0);
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(human(e.1)); });
                            });
                        }
                    });
                }
                Tab::Compress => {
                    ui.label("Arrastra archivos o carpetas aqui, o usa los botones.");
                    ui.horizontal(|ui| {
                        if ui.button("Agregar archivos...").clicked() { act = Some(Act::AddFiles); }
                        if ui.button("Agregar carpeta...").clicked() { act = Some(Act::AddDir); }
                        if ui.button("Limpiar").clicked() { act = Some(Act::Clear); }
                    });
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut self.use7z, true, "7Z (menor tamano, LZMA2)");
                        ui.radio_value(&mut self.use7z, false, "ZIP (compatible, nivel 9)");
                    });
                    if ui.add_enabled(!busy && !self.sources.is_empty(), egui::Button::new("Comprimir")).clicked() { act = Some(Act::Compress); }
                    ui.separator();
                    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for p in &self.sources { ui.label(p.display().to_string()); }
                    });
                }
                Tab::About => {
                    ui.heading(APP_NAME);
                    ui.label(format!("Version {VERSION}"));
                    ui.label("Tipo: utilidad de escritorio para Windows (Rust).");
                    ui.label("De que trata: abre y muestra el contenido de ISO, RAR, ZIP y 7Z; descomprime, monta ISO como unidad virtual (estilo PowerISO) y comprime a ZIP o 7Z al menor tamano.");
                    ui.label("Nota: RAR e ISO (extraer/ver) usan 7-Zip si esta instalado; ZIP y 7Z son nativos.");
                    ui.separator();
                    ui.heading("Informacion del desarrollador");
                    ui.label(format!("Desarrollador: {DEV}"));
                    ui.label(format!("Telefono: {PHONE}"));
                    ui.label(format!("GitHub: {GITHUB}"));
                    ui.label(format!("Esta app: {REPO}"));
                    ui.horizontal(|ui| {
                        if ui.button("GitHub del desarrollador").clicked() { open_url(GITHUB); }
                        if ui.button("Repositorio de la app").clicked() { open_url(REPO); }
                    });
                    ui.separator();
                    ui.heading("Mas apps del desarrollador");
                    ui.horizontal(|ui| {
                        if ui.button("Descargar Utortment").clicked() { open_url(URL_UTORTMENT); }
                        if ui.button("Descargar Viking Download Manager").clicked() { open_url(URL_VIKING); }
                    });
                }
            }
        });

        match act {
            Some(Act::Open) => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Archivos", &["iso", "rar", "zip", "7z", "cab", "tar", "gz", "img"]).pick_file() { self.open_file(p); }
            }
            Some(Act::Extract) => {
                if let (Some(p), Some(d)) = (self.file.clone(), rfd::FileDialog::new().set_title("Carpeta de destino").pick_folder()) {
                    let stem = p.file_stem().map(|s| s.to_os_string()).unwrap_or_default();
                    let dest = d.join(stem);
                    let k = self.kind;
                    self.spawn(ctx, move || {
                        extract(&p, k, &dest)?;
                        let _ = Command::new("explorer").arg(&dest).spawn();
                        Ok(format!("Listo: {}", dest.display()))
                    });
                }
            }
            Some(Act::Mount) => { if let Some(p) = self.file.clone() { self.spawn(ctx, move || mount(&p)); } }
            Some(Act::Unmount) => { if let Some(p) = self.file.clone() { self.spawn(ctx, move || unmount(&p)); } }
            Some(Act::AddFiles) => { if let Some(v) = rfd::FileDialog::new().pick_files() { self.sources.extend(v); } }
            Some(Act::AddDir) => { if let Some(d) = rfd::FileDialog::new().pick_folder() { self.sources.push(d); } }
            Some(Act::Clear) => self.sources.clear(),
            Some(Act::Compress) => {
                let ext = if self.use7z { "7z" } else { "zip" };
                if let Some(dest) = rfd::FileDialog::new().add_filter(ext, &[ext]).set_file_name(format!("archivo.{ext}")).save_file() {
                    let (src, z) = (self.sources.clone(), self.use7z);
                    self.spawn(ctx, move || {
                        compress(&src, &dest, z)?;
                        let size = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                        Ok(format!("Creado {} ({})", dest.display(), human(size)))
                    });
                }
            }
            None => {}
        }
    }
}

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([860.0, 580.0])
            .with_min_inner_size([640.0, 420.0])
            .with_drag_and_drop(true)
            .with_icon(egui::IconData { rgba: icon::rgba(64), width: 64, height: 64 }),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|cc| {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Ok(Box::new(App::new()))
    }))
}
