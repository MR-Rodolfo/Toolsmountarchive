#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod icon;
mod isowrite;

use eframe::egui::{self, Color32, RichText};
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zip::write::SimpleFileOptions;

const APP_NAME: &str = "Toolsmountarchive";
const VERSION: &str = "2.2.0";
const DEV: &str = "xyvenqorix";
// Pon aqui tu telefono (si lo dejas vacio no se muestra).
const PHONE: &str = "";
const GITHUB: &str = "https://github.com/MR-Rodolfo";
const REPO: &str = "https://github.com/MR-Rodolfo/Toolsmountarchive";
const URL_UTORTMENT: &str = "https://github.com/MR-Rodolfo/utortment/releases/download/Utortment010/utortment.zip";
const URL_VIKING: &str = "https://github.com/MR-Rodolfo/vikingfileDownloadManager/releases/download/vikingfileDownloadManager3.0/viking-download-manager.exe";

const ACCENT: Color32 = Color32::from_rgb(98, 104, 240);
const ACCENT_LIGHT: Color32 = Color32::from_rgb(140, 150, 255);
const CARD: Color32 = Color32::from_rgb(32, 35, 48);

// ---------------------------------------------------------------- utilidades

fn es<E: ToString>(e: E) -> String { e.to_string() }
fn cancel_err() -> io::Error { io::Error::new(io::ErrorKind::Other, "Cancelado") }

fn human(b: u64) -> String {
    let mut v = b as f64;
    for u in ["B", "KB", "MB", "GB", "TB"] {
        if v < 1024.0 { return format!("{:.1} {u}", v); }
        v /= 1024.0;
    }
    format!("{:.1} PB", v)
}

fn run(c: &mut Command) -> io::Result<std::process::Output> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // sin ventana de consola
    }
    c.output()
}

fn open_url(u: &str) { let _ = run(Command::new("cmd").args(["/C", "start", "", u])); }

fn find_rar() -> Option<PathBuf> {
    for p in [r"C:\Program Files\WinRAR\Rar.exe", r"C:\Program Files (x86)\WinRAR\Rar.exe"] {
        if Path::new(p).exists() { return Some(p.into()); }
    }
    None
}

// ---------------------------------------------------------------- progreso

#[derive(Default)]
struct Prog {
    busy: AtomicBool,
    cancel: AtomicBool,
    done: AtomicU64,
    total: AtomicU64,
    text: Mutex<String>,
    msg: Mutex<String>,
    start: Mutex<Option<Instant>>,
}
impl Prog {
    fn add(&self, n: u64) { self.done.fetch_add(n, SeqCst); }
    fn cancelled(&self) -> bool { self.cancel.load(SeqCst) }
    fn say(&self, s: &str) { *self.text.lock().unwrap() = s.to_string(); }
}

// Devuelve cuantos bytes se copiaron.
fn copy_prog<R: Read, W: Write>(r: &mut R, w: &mut W, p: &Prog) -> io::Result<u64> {
    let mut buf = vec![0u8; 256 * 1024];
    let mut tot = 0u64;
    loop {
        if p.cancelled() { return Err(cancel_err()); }
        let n = r.read(&mut buf)?;
        if n == 0 { break; }
        w.write_all(&buf[..n])?;
        p.add(n as u64);
        tot += n as u64;
    }
    Ok(tot)
}

struct PR<'a, R> { r: R, p: &'a Prog }
impl<R: Read> Read for PR<'_, R> {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        if self.p.cancelled() { return Err(cancel_err()); }
        let n = self.r.read(b)?;
        self.p.add(n as u64);
        Ok(n)
    }
}

// ---------------------------------------------------------------- tipos

#[derive(Clone, Copy, PartialEq)]
enum Kind { Zip, SevenZ, Rar, Iso, Tar, TarGz, Other }
impl Kind {
    fn of(p: &Path) -> Kind {
        let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
        if n.ends_with(".tar.gz") || n.ends_with(".tgz") { return Kind::TarGz; }
        match n.rsplit('.').next().unwrap_or("") {
            "zip" => Kind::Zip,
            "7z" => Kind::SevenZ,
            "rar" => Kind::Rar,
            "iso" => Kind::Iso,
            "tar" => Kind::Tar,
            _ => Kind::Other,
        }
    }
    fn label(self) -> &'static str {
        match self { Kind::Zip => "ZIP", Kind::SevenZ => "7Z", Kind::Rar => "RAR", Kind::Iso => "ISO", Kind::Tar => "TAR", Kind::TarGz => "TAR.GZ", Kind::Other => "Archivo" }
    }
    fn icon(self) -> &'static str { if self == Kind::Iso { "💿" } else { "📦" } }
}

#[derive(Clone, Copy, PartialEq)]
enum Fmt { Zip, SevenZ, Tar, TarGz, Rar, Iso }
impl Fmt {
    fn ext(self) -> &'static str { match self { Fmt::Zip => "zip", Fmt::SevenZ => "7z", Fmt::Tar => "tar", Fmt::TarGz => "tar.gz", Fmt::Rar => "rar", Fmt::Iso => "iso" } }
    fn label(self) -> &'static str { match self { Fmt::Zip => "ZIP", Fmt::SevenZ => "7Z", Fmt::Tar => "TAR", Fmt::TarGz => "TAR.GZ", Fmt::Rar => "RAR", Fmt::Iso => "ISO" } }
    fn has_level(self) -> bool { matches!(self, Fmt::Zip | Fmt::TarGz | Fmt::Rar) }
}

#[derive(Clone)]
struct Entry { name: String, size: u64, dir: bool }

#[derive(PartialEq, Clone, Copy)]
enum Tab { Open, Compress, About }
enum Act { Open, Extract, Mount, Unmount, Close, ToIso, AddFiles, AddDir, Clear, Compress, Remove(usize) }

// ---------------------------------------------------------------- ISO 9660 / Joliet (nativo)

struct IsoEnt { path: String, dir: bool, size: u64, ext: Vec<(u64, u64)> }

fn u32le(b: &[u8]) -> u64 { u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as u64 }

fn read_iso(path: &Path) -> Result<Vec<IsoEnt>, String> {
    let mut f = File::open(path).map_err(es)?;
    let mut root: Option<(u64, u64)> = None;
    let mut joliet = false;
    let mut sec = [0u8; 2048];
    for n in 16u64..48 {
        f.seek(SeekFrom::Start(n * 2048)).map_err(es)?;
        if f.read_exact(&mut sec).is_err() { break; }
        if &sec[1..6] != b"CD001" { break; }
        let esc = &sec[88..91];
        let is_j = esc == b"%/@" || esc == b"%/C" || esc == b"%/E";
        if sec[0] == 1 && root.is_none() {
            root = Some((u32le(&sec[158..162]), u32le(&sec[166..170])));
        } else if sec[0] == 2 && is_j {
            root = Some((u32le(&sec[158..162]), u32le(&sec[166..170])));
            joliet = true;
        } else if sec[0] == 255 {
            break;
        }
    }
    let (rl, rn) = root.ok_or("No es una ISO ISO9660 valida (si es UDF, usa Montar).")?;
    let mut out: Vec<IsoEnt> = vec![];
    let mut stack = vec![(rl, rn, String::new())];
    while let Some((lba, len, prefix)) = stack.pop() {
        if len > 512 * 1024 * 1024 { continue; }
        let mut data = vec![0u8; len as usize];
        f.seek(SeekFrom::Start(lba * 2048)).map_err(es)?;
        f.read_exact(&mut data).map_err(es)?;
        let mut i = 0usize;
        let mut pending: Option<IsoEnt> = None;
        while i < data.len() {
            let l = data[i] as usize;
            if l == 0 { i = (i / 2048 + 1) * 2048; continue; }
            if i + l > data.len() || l < 34 { break; }
            let r = &data[i..i + l];
            i += l;
            let flags = r[25];
            let nl = r[32] as usize;
            if 33 + nl > r.len() { break; }
            let nm = &r[33..33 + nl];
            if nl == 1 && (nm[0] == 0 || nm[0] == 1) { continue; }
            let mut name = if joliet {
                let u: Vec<u16> = nm.chunks(2).map(|c| u16::from_be_bytes([c[0], c.get(1).copied().unwrap_or(0)])).collect();
                String::from_utf16_lossy(&u)
            } else {
                nm.iter().map(|&b| b as char).collect::<String>()
            };
            if let Some(k) = name.find(';') { name.truncate(k); }
            if !joliet && name.ends_with('.') { name.pop(); }
            let elba = u32le(&r[2..6]);
            let elen = u32le(&r[10..14]);
            let full = format!("{prefix}{name}");
            if flags & 2 != 0 {
                let d = format!("{full}/");
                out.push(IsoEnt { path: d.clone(), dir: true, size: 0, ext: vec![] });
                stack.push((elba, elen, d));
            } else {
                if matches!(&pending, Some(pe) if pe.path == full) {
                    let pe = pending.as_mut().unwrap();
                    pe.ext.push((elba, elen));
                    pe.size += elen;
                } else {
                    if let Some(pe) = pending.take() { out.push(pe); }
                    pending = Some(IsoEnt { path: full, dir: false, size: elen, ext: vec![(elba, elen)] });
                }
                if flags & 0x80 == 0 {
                    if let Some(pe) = pending.take() { out.push(pe); }
                }
            }
        }
        if let Some(pe) = pending.take() { out.push(pe); }
    }
    out.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    Ok(out)
}

fn safe(rel: &str) -> PathBuf {
    let mut p = PathBuf::new();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." { continue; }
        p.push(part.replace(|c| "<>:\"|?*\\".contains(c), "_"));
    }
    p
}

fn extract_iso(path: &Path, dest: &Path, p: &Prog) -> io::Result<()> {
    let ents = read_iso(path).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    let mut f = File::open(path)?;
    for e in &ents {
        if p.cancelled() { return Err(cancel_err()); }
        let out = dest.join(safe(&e.path));
        if e.dir {
            fs::create_dir_all(&out)?;
        } else {
            if let Some(par) = out.parent() { fs::create_dir_all(par)?; }
            p.say(&e.path);
            let mut o = BufWriter::new(File::create(&out)?);
            for &(lba, len) in &e.ext {
                f.seek(SeekFrom::Start(lba * 2048))?;
                let mut t = (&mut f).take(len);
                copy_prog(&mut t, &mut o, p)?;
            }
            o.flush()?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- listar / extraer

fn open_tar(path: &Path, gz: bool) -> Result<tar::Archive<Box<dyn Read>>, String> {
    let f = BufReader::new(File::open(path).map_err(es)?);
    let r: Box<dyn Read> = if gz { Box::new(flate2::read::GzDecoder::new(f)) } else { Box::new(f) };
    Ok(tar::Archive::new(r))
}

fn list(path: &Path, kind: Kind) -> Result<Vec<Entry>, String> {
    let mut v = vec![];
    match kind {
        Kind::Zip => {
            let mut a = zip::ZipArchive::new(BufReader::new(File::open(path).map_err(es)?)).map_err(es)?;
            for i in 0..a.len() {
                let f = a.by_index(i).map_err(es)?;
                v.push(Entry { name: f.name().to_string(), size: f.size(), dir: f.is_dir() });
            }
        }
        Kind::SevenZ => {
            let r = sevenz_rust::SevenZReader::open(path, sevenz_rust::Password::empty()).map_err(es)?;
            for f in r.archive().files.iter() {
                v.push(Entry { name: f.name().to_string(), size: f.size(), dir: f.is_directory() });
            }
        }
        Kind::Rar => {
            let ar = unrar::Archive::new(&path).open_for_listing().map_err(es)?;
            for e in ar {
                let e = e.map_err(es)?;
                v.push(Entry { name: e.filename.to_string_lossy().to_string(), size: e.unpacked_size, dir: e.is_directory() });
            }
        }
        Kind::Iso => {
            for e in read_iso(path)? { v.push(Entry { name: e.path, size: e.size, dir: e.dir }); }
        }
        Kind::Tar | Kind::TarGz => {
            let mut ar = open_tar(path, kind == Kind::TarGz)?;
            for e in ar.entries().map_err(es)? {
                let e = e.map_err(es)?;
                v.push(Entry { name: e.path().map_err(es)?.to_string_lossy().to_string(), size: e.size(), dir: e.header().entry_type().is_dir() });
            }
        }
        Kind::Other => return Err("Formato no soportado".into()),
    }
    Ok(v)
}

fn extract(path: &Path, kind: Kind, dest: &Path, p: &Prog) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(es)?;
    match kind {
        Kind::Zip => {
            let mut a = zip::ZipArchive::new(BufReader::new(File::open(path).map_err(es)?)).map_err(es)?;
            for i in 0..a.len() {
                if p.cancelled() { return Err("Cancelado".into()); }
                let mut f = a.by_index(i).map_err(es)?;
                let Some(rel) = f.enclosed_name() else { continue };
                let out = dest.join(rel);
                p.say(f.name());
                if f.is_dir() {
                    fs::create_dir_all(&out).map_err(es)?;
                } else {
                    if let Some(par) = out.parent() { fs::create_dir_all(par).map_err(es)?; }
                    let mut o = BufWriter::new(File::create(&out).map_err(es)?);
                    copy_prog(&mut f, &mut o, p).map_err(es)?;
                    o.flush().map_err(es)?;
                }
            }
            Ok(())
        }
        Kind::SevenZ => {
            sevenz_rust::decompress_file_with_extract_fn(path, dest, |entry, reader, dp| {
                if p.cancelled() { return Ok(false); }
                p.say(entry.name());
                let r = sevenz_rust::default_entry_extract_fn(entry, reader, dp);
                p.add(entry.size());
                r
            })
            .map_err(es)?;
            if p.cancelled() { return Err("Cancelado".into()); }
            Ok(())
        }
        Kind::Rar => {
            let mut ar = unrar::Archive::new(&path).open_for_processing().map_err(es)?;
            while let Some(h) = ar.read_header().map_err(es)? {
                if p.cancelled() { return Err("Cancelado".into()); }
                let name = h.entry().filename.to_string_lossy().to_string();
                let size = h.entry().unpacked_size;
                let is_file = h.entry().is_file();
                p.say(&name);
                ar = if is_file {
                    let n = h.extract_with_base(dest).map_err(es)?;
                    p.add(size);
                    n
                } else {
                    h.skip().map_err(es)?
                };
            }
            Ok(())
        }
        Kind::Iso => extract_iso(path, dest, p).map_err(es),
        Kind::Tar | Kind::TarGz => {
            let mut ar = open_tar(path, kind == Kind::TarGz)?;
            for e in ar.entries().map_err(es)? {
                if p.cancelled() { return Err("Cancelado".into()); }
                let mut e = e.map_err(es)?;
                let size = e.size();
                p.say(&e.path().map_err(es)?.to_string_lossy());
                e.unpack_in(dest).map_err(es)?;
                p.add(size);
            }
            Ok(())
        }
        Kind::Other => Err("Formato no soportado".into()),
    }
}

// ---------------------------------------------------------------- montar ISO (Windows)

fn ps(script: &str) -> Result<String, String> {
    let o = run(Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script])).map_err(es)?;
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

// ---------------------------------------------------------------- comprimir

struct Item { path: PathBuf, name: String, dir: bool, size: u64 }

fn walk(base: &Path, p: &Path, out: &mut Vec<Item>) -> io::Result<()> {
    let name = p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/");
    let md = fs::metadata(p)?;
    if md.is_dir() {
        out.push(Item { path: p.to_path_buf(), name, dir: true, size: 0 });
        for e in fs::read_dir(p)? { walk(base, &e?.path(), out)?; }
    } else {
        out.push(Item { path: p.to_path_buf(), name, dir: false, size: md.len() });
    }
    Ok(())
}

fn write_tar<W: Write>(w: W, items: &[Item], p: &Prog) -> Result<W, String> {
    let mut b = tar::Builder::new(w);
    for it in items {
        if p.cancelled() { return Err("Cancelado".into()); }
        p.say(&it.name);
        if it.dir {
            b.append_dir(&it.name, &it.path).map_err(es)?;
        } else {
            let md = fs::metadata(&it.path).map_err(es)?;
            let mut h = tar::Header::new_gnu();
            h.set_metadata(&md);
            let f = File::open(&it.path).map_err(es)?;
            b.append_data(&mut h, &it.name, PR { r: f, p }).map_err(es)?;
        }
    }
    b.into_inner().map_err(es)
}

fn compress(src: &[PathBuf], dest: &Path, fmt: Fmt, lvl: usize, rar: Option<PathBuf>, p: &Prog) -> Result<(), String> {
    if fmt == Fmt::Rar {
        let rar = rar.ok_or("RAR necesita WinRAR instalado")?;
        let _ = fs::remove_file(dest);
        p.total.store(0, SeqCst);
        let m = format!("-m{}", [1, 3, 5][lvl.min(2)]);
        let o = run(Command::new(rar).args(["a", "-r", "-ep1", "-idq", &m]).arg(dest).args(src)).map_err(es)?;
        return if o.status.success() { Ok(()) } else { Err("WinRAR fallo al crear el RAR".into()) };
    }
    let mut items = vec![];
    for s in src {
        let base = s.parent().unwrap_or(Path::new(""));
        walk(base, s, &mut items).map_err(es)?;
    }
    p.total.store(items.iter().map(|i| i.size).sum(), SeqCst);
    if fmt == Fmt::Iso {
        let label = dest.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        return isowrite::write_iso(&items, dest, &label, p);
    }
    let level = [1u32, 6, 9][lvl.min(2)];
    match fmt {
        Fmt::Zip => {
            let mut w = zip::ZipWriter::new(BufWriter::new(File::create(dest).map_err(es)?));
            for it in &items {
                if p.cancelled() { return Err("Cancelado".into()); }
                p.say(&it.name);
                let o = SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .compression_level(Some(level as i64))
                    .large_file(it.size > 0xFFFF_FFFF);
                if it.dir {
                    w.add_directory(format!("{}/", it.name), o).map_err(es)?;
                } else {
                    w.start_file(it.name.clone(), o).map_err(es)?;
                    let mut f = File::open(&it.path).map_err(es)?;
                    copy_prog(&mut f, &mut w, p).map_err(es)?;
                }
            }
            w.finish().map_err(es)?;
        }
        Fmt::SevenZ => {
            let mut w = sevenz_rust::SevenZWriter::create(dest).map_err(es)?;
            for it in &items {
                if p.cancelled() { return Err("Cancelado".into()); }
                p.say(&it.name);
                let e = sevenz_rust::SevenZArchiveEntry::from_path(&it.path, it.name.clone());
                if it.dir {
                    w.push_archive_entry::<&[u8]>(e, None).map_err(es)?;
                } else {
                    let f = File::open(&it.path).map_err(es)?;
                    w.push_archive_entry(e, Some(PR { r: f, p })).map_err(es)?;
                }
            }
            w.finish().map_err(es)?;
        }
        Fmt::Tar => {
            let mut w = write_tar(BufWriter::new(File::create(dest).map_err(es)?), &items, p)?;
            w.flush().map_err(es)?;
        }
        Fmt::TarGz => {
            let enc = flate2::write::GzEncoder::new(BufWriter::new(File::create(dest).map_err(es)?), flate2::Compression::new(level));
            let enc = write_tar(enc, &items, p)?;
            enc.finish().map_err(es)?;
        }
        Fmt::Rar | Fmt::Iso => {}
    }
    Ok(())
}

// ---------------------------------------------------------------- convertir un archivo comprimido a ISO

// Extrae a una carpeta temporal, arma la ISO y borra lo temporal.
fn to_iso(src: &Path, kind: Kind, dest: &Path, label: &str, p: &Prog) -> Result<(), String> {
    let tmp = std::env::temp_dir().join(format!("tma_iso_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let r = (|| {
        extract(src, kind, &tmp, p)?;
        let mut items = vec![];
        for e in fs::read_dir(&tmp).map_err(es)? {
            walk(&tmp, &e.map_err(es)?.path(), &mut items).map_err(es)?;
        }
        isowrite::write_iso(&items, dest, label, p)
    })();
    let _ = fs::remove_dir_all(&tmp);
    r
}

// ---------------------------------------------------------------- app

struct App {
    tab: Tab,
    file: Option<PathBuf>,
    file_size: u64,
    kind: Kind,
    entries: Vec<Entry>,
    filter: String,
    make_sub: bool,
    open_after: bool,
    sources: Vec<PathBuf>,
    fmt: Fmt,
    lvl: usize,
    rar: Option<PathBuf>,
    p: Arc<Prog>,
}

impl App {
    fn new() -> Self {
        let p = Arc::new(Prog::default());
        *p.msg.lock().unwrap() = "Listo. Arrastra un archivo a la ventana.".into();
        App { tab: Tab::Open, file: None, file_size: 0, kind: Kind::Other, entries: vec![], filter: String::new(),
              make_sub: true, open_after: true, sources: vec![], fmt: Fmt::SevenZ, lvl: 2, rar: find_rar(), p }
    }
    fn msg(&self, s: impl Into<String>) { *self.p.msg.lock().unwrap() = s.into(); }
    fn open_file(&mut self, p: PathBuf) {
        self.kind = Kind::of(&p);
        self.filter.clear();
        self.file_size = fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        match list(&p, self.kind) {
            Ok(v) => { self.msg(format!("{} abierto: {} elementos", self.kind.label(), v.len())); self.entries = v; }
            Err(e) => { self.entries.clear(); self.msg(format!("No se pudo listar: {e}")); }
        }
        self.file = Some(p);
    }
    fn spawn<F>(&self, ctx: &egui::Context, total: u64, label: &str, f: F)
    where F: FnOnce(&Prog) -> Result<String, String> + Send + 'static {
        let (p, ctx) = (self.p.clone(), ctx.clone());
        p.done.store(0, SeqCst);
        p.total.store(total, SeqCst);
        p.cancel.store(false, SeqCst);
        p.say(label);
        *p.start.lock().unwrap() = Some(Instant::now());
        p.busy.store(true, SeqCst);
        std::thread::spawn(move || {
            let r = f(&p);
            let m = match r {
                Ok(s) => s,
                Err(e) => if p.cancelled() { "Cancelado".to_string() } else { format!("Error: {e}") },
            };
            *p.msg.lock().unwrap() = m;
            p.busy.store(false, SeqCst);
            ctx.request_repaint();
        });
    }
}

fn setup_style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    v.panel_fill = Color32::from_rgb(22, 24, 33);
    v.selection.bg_fill = ACCENT;
    let r = egui::Rounding::same(8.0);
    v.widgets.noninteractive.rounding = r;
    v.widgets.inactive.rounding = r;
    v.widgets.hovered.rounding = r;
    v.widgets.active.rounding = r;
    v.widgets.open.rounding = r;
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(10.0, 10.0);
        s.spacing.button_padding = egui::vec2(14.0, 8.0);
        s.text_styles.insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Button, egui::FontId::proportional(15.0));
        s.text_styles.insert(egui::TextStyle::Heading, egui::FontId::proportional(24.0));
    });
}

fn primary(t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t.to_string()).strong().color(Color32::WHITE)).fill(ACCENT).min_size(egui::vec2(150.0, 38.0))
}
fn secondary(t: &str) -> egui::Button<'static> {
    egui::Button::new(t.to_string()).min_size(egui::vec2(110.0, 38.0))
}
fn card() -> egui::Frame {
    egui::Frame::none().fill(CARD).rounding(egui::Rounding::same(12.0)).inner_margin(egui::Margin::same(16.0))
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            if let Some(p) = f.path {
                if self.tab == Tab::Compress {
                    if !self.sources.contains(&p) { self.sources.push(p); }
                } else {
                    self.tab = Tab::Open;
                    self.open_file(p);
                }
            }
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let busy = self.p.busy.load(SeqCst);
        if busy { ctx.request_repaint_after(Duration::from_millis(100)); }
        let mut act: Option<Act> = None;

        egui::SidePanel::left("nav").exact_width(200.0).resizable(false).show(ctx, |ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(APP_NAME).size(20.0).strong().color(ACCENT_LIGHT));
            ui.label(RichText::new(format!("version {VERSION}")).weak());
            ui.add_space(16.0);
            for (t, label) in [(Tab::Open, "📂  Abrir y extraer"), (Tab::Compress, "🗜  Comprimir"), (Tab::About, "ℹ  Desarrollador")] {
                if ui.add_sized([180.0, 40.0], egui::SelectableLabel::new(self.tab == t, label)).clicked() { self.tab = t; }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                ui.label(RichText::new(format!("por {DEV}")).weak());
            });
        });

        egui::TopBottomPanel::bottom("bar").show(ctx, |ui| {
            ui.add_space(6.0);
            if busy {
                let total = self.p.total.load(SeqCst);
                let done = self.p.done.load(SeqCst).min(total.max(1));
                let text = self.p.text.lock().unwrap().clone();
                if total > 0 {
                    let secs = self.p.start.lock().unwrap().map(|s| s.elapsed().as_secs_f64()).unwrap_or(0.0).max(0.001);
                    let speed = (done as f64 / secs) as u64;
                    ui.add(egui::ProgressBar::new(done as f32 / total as f32).show_percentage().animate(true).fill(ACCENT).desired_height(22.0));
                    ui.horizontal(|ui| {
                        ui.label(format!("{} / {}   ·   {}/s", human(done), human(total), human(speed)));
                        if ui.button("Cancelar").clicked() { self.p.cancel.store(true, SeqCst); }
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Trabajando...");
                        if ui.button("Cancelar").clicked() { self.p.cancel.store(true, SeqCst); }
                    });
                }
                ui.label(RichText::new(text).weak());
            } else {
                ui.label(self.p.msg.lock().unwrap().clone());
            }
            ui.add_space(6.0);
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.tab {
                Tab::Open => {
                    if self.file.is_none() {
                        let stroke = egui::Stroke::new(2.0, if hovering { ACCENT_LIGHT } else { Color32::from_gray(80) });
                        egui::Frame::none().fill(CARD).stroke(stroke).rounding(egui::Rounding::same(16.0)).inner_margin(egui::Margin::same(40.0)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new("💿 📦").size(48.0));
                                ui.heading("Arrastra aqui tu archivo");
                                ui.label("ISO, RAR, ZIP, 7Z, TAR, TAR.GZ");
                                if ui.add(primary("Elegir archivo...")).clicked() { act = Some(Act::Open); }
                            });
                        });
                    } else {
                        let name = self.file.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let full = self.file.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
                        card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(self.kind.icon()).size(40.0));
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(name).size(20.0).strong());
                                    ui.label(format!("{}  ·  {}  ·  {} elementos", self.kind.label(), human(self.file_size), self.entries.len()));
                                    ui.label(RichText::new(full).weak().small());
                                });
                            });
                            ui.horizontal_wrapped(|ui| {
                                if ui.add_enabled(!busy, primary("Extraer todo")).clicked() { act = Some(Act::Extract); }
                                if self.kind == Kind::Iso {
                                    if ui.add_enabled(!busy, secondary("Montar")).clicked() { act = Some(Act::Mount); }
                                    if ui.add_enabled(!busy, secondary("Desmontar")).clicked() { act = Some(Act::Unmount); }
                                }
                                if !matches!(self.kind, Kind::Iso | Kind::Other) {
                                    if ui.add_enabled(!busy, secondary("Convertir a ISO")).clicked() { act = Some(Act::ToIso); }
                                }
                                if ui.add_enabled(!busy, secondary("Abrir otro")).clicked() { act = Some(Act::Open); }
                                if ui.add_enabled(!busy, secondary("Cerrar")).clicked() { act = Some(Act::Close); }
                            });
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut self.make_sub, "Crear carpeta con el nombre del archivo");
                                ui.checkbox(&mut self.open_after, "Abrir carpeta al terminar");
                            });
                        });
                        if self.kind == Kind::Iso && self.entries.iter().filter(|e| !e.dir).count() <= 2 {
                            ui.colored_label(Color32::from_rgb(255, 200, 90), "Esta ISO parece UDF (tipico de Windows): usa Montar para ver todo su contenido.");
                        }
                        ui.horizontal(|ui| {
                            ui.label("🔍");
                            ui.add(egui::TextEdit::singleline(&mut self.filter).hint_text("Buscar dentro del archivo...").desired_width(300.0));
                        });
                        let q = self.filter.to_lowercase();
                        let items: Vec<&Entry> = self.entries.iter().filter(|e| q.is_empty() || e.name.to_lowercase().contains(&q)).collect();
                        card().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, 24.0, items.len(), |ui, range| {
                                for i in range {
                                    let e = items[i];
                                    ui.horizontal(|ui| {
                                        ui.label(if e.dir { "📁" } else { "📄" });
                                        ui.label(&e.name);
                                        if !e.dir {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { ui.label(RichText::new(human(e.size)).weak()); });
                                        }
                                    });
                                }
                            });
                        });
                    }
                }
                Tab::Compress => {
                    ui.heading("Comprimir");
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!busy, primary("Agregar archivos")).clicked() { act = Some(Act::AddFiles); }
                            if ui.add_enabled(!busy, secondary("Agregar carpeta")).clicked() { act = Some(Act::AddDir); }
                            if ui.add_enabled(!busy, secondary("Limpiar")).clicked() { act = Some(Act::Clear); }
                        });
                        ui.label(RichText::new("Tambien puedes arrastrar archivos y carpetas a la ventana.").weak());
                        ui.separator();
                        ui.label("Formato:");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut self.fmt, Fmt::Zip, "ZIP");
                            ui.selectable_value(&mut self.fmt, Fmt::SevenZ, "7Z");
                            ui.selectable_value(&mut self.fmt, Fmt::Tar, "TAR");
                            ui.selectable_value(&mut self.fmt, Fmt::TarGz, "TAR.GZ");
                            ui.selectable_value(&mut self.fmt, Fmt::Iso, "ISO");
                            let ok = self.rar.is_some();
                            ui.add_enabled_ui(ok, |ui| { ui.selectable_value(&mut self.fmt, Fmt::Rar, "RAR"); })
                                .response.on_disabled_hover_text("RAR es un formato propietario: requiere WinRAR instalado.");
                        });
                        if self.fmt.has_level() {
                            egui::ComboBox::from_label("Nivel de compresion").selected_text(["Rapido", "Normal", "Maximo"][self.lvl.min(2)]).show_ui(ui, |ui| {
                                for (i, n) in ["Rapido", "Normal", "Maximo"].iter().enumerate() { ui.selectable_value(&mut self.lvl, i, *n); }
                            });
                        }
                        ui.horizontal(|ui| {
                            let can = !busy && !self.sources.is_empty();
                            if ui.add_enabled(can, primary(&format!("Crear {}", self.fmt.label()))).clicked() { act = Some(Act::Compress); }
                        });
                    });
                    ui.label(format!("{} elementos para comprimir", self.sources.len()));
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                            for (i, p) in self.sources.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    if ui.small_button("✕").clicked() { act = Some(Act::Remove(i)); }
                                    ui.label(if p.is_dir() { "📁" } else { "📄" });
                                    ui.label(p.display().to_string());
                                });
                            }
                        });
                    });
                }
                Tab::About => {
                    ui.heading(APP_NAME);
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(format!("Version {VERSION}  ·  Utilidad de escritorio para Windows (Rust)"));
                        ui.label("Abre y muestra el contenido de ISO, RAR, ZIP, 7Z y TAR sin necesitar otros programas, extrae con barra de progreso, monta ISO como unidad virtual, comprime a ZIP, 7Z, TAR, TAR.GZ y RAR (con WinRAR) y crea ISO (ISO 9660 + Joliet) desde carpetas o convirtiendo otros formatos.");
                    });
                    ui.heading("Desarrollador");
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(DEV).size(20.0).strong());
                        if !PHONE.is_empty() { ui.label(format!("Telefono: {PHONE}")); }
                        ui.label(format!("GitHub: {GITHUB}"));
                        ui.horizontal(|ui| {
                            if ui.add(secondary("Mi GitHub")).clicked() { open_url(GITHUB); }
                            if ui.add(secondary("Repositorio de la app")).clicked() { open_url(REPO); }
                        });
                    });
                    ui.heading("Mas apps del desarrollador");
                    card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            if ui.add(primary("Descargar Utortment")).clicked() { open_url(URL_UTORTMENT); }
                            if ui.add(primary("Descargar Viking Download Manager")).clicked() { open_url(URL_VIKING); }
                        });
                    });
                }
            }
        });

        match act {
            Some(Act::Open) => {
                if let Some(p) = rfd::FileDialog::new().add_filter("Archivos", &["iso", "rar", "zip", "7z", "tar", "gz", "tgz"]).pick_file() { self.open_file(p); }
            }
            Some(Act::Close) => { self.file = None; self.entries.clear(); self.msg("Listo. Arrastra un archivo a la ventana."); }
            Some(Act::Extract) => {
                if let Some(p) = self.file.clone() {
                    if let Some(d) = rfd::FileDialog::new().set_title("Elige donde extraer").pick_folder() {
                        let dest = if self.make_sub { d.join(p.file_stem().unwrap_or(std::ffi::OsStr::new("salida"))) } else { d };
                        let total: u64 = self.entries.iter().map(|e| e.size).sum();
                        let (k, open) = (self.kind, self.open_after);
                        self.spawn(ctx, total, "Extrayendo...", move |pr| {
                            extract(&p, k, &dest, pr)?;
                            if open { let _ = Command::new("explorer").arg(&dest).spawn(); }
                            Ok(format!("Listo: {}", dest.display()))
                        });
                    }
                }
            }
            Some(Act::ToIso) => {
                if let Some(p) = self.file.clone() {
                    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "salida".to_string());
                    if let Some(dest) = rfd::FileDialog::new().set_title("Guardar ISO como").add_filter("ISO", &["iso"]).set_file_name(format!("{stem}.iso")).save_file() {
                        let k = self.kind;
                        // extraer + escribir: la barra cuenta las dos fases
                        let total: u64 = self.entries.iter().map(|e| e.size).sum::<u64>() * 2;
                        self.spawn(ctx, total, "Convirtiendo a ISO...", move |pr| {
                            let r = to_iso(&p, k, &dest, &stem, pr);
                            if r.is_err() { let _ = fs::remove_file(&dest); }
                            r?;
                            let size = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                            Ok(format!("Creado {} ({})", dest.display(), human(size)))
                        });
                    }
                }
            }
            Some(Act::Mount) => { if let Some(p) = self.file.clone() { self.spawn(ctx, 0, "Montando ISO...", move |_| mount(&p)); } }
            Some(Act::Unmount) => { if let Some(p) = self.file.clone() { self.spawn(ctx, 0, "Desmontando...", move |_| unmount(&p)); } }
            Some(Act::AddFiles) => { if let Some(v) = rfd::FileDialog::new().pick_files() { self.sources.extend(v); } }
            Some(Act::AddDir) => { if let Some(d) = rfd::FileDialog::new().pick_folder() { self.sources.push(d); } }
            Some(Act::Clear) => self.sources.clear(),
            Some(Act::Remove(i)) => { if i < self.sources.len() { self.sources.remove(i); } }
            Some(Act::Compress) => {
                let fmt = self.fmt;
                let filt = fmt.ext().rsplit('.').next().unwrap_or("zip").to_string();
                if let Some(dest) = rfd::FileDialog::new().add_filter(fmt.label(), &[filt.as_str()]).set_file_name(format!("archivo.{}", fmt.ext())).save_file() {
                    let (src, lvl, rar) = (self.sources.clone(), self.lvl, self.rar.clone());
                    self.spawn(ctx, 0, "Comprimiendo...", move |pr| {
                        let r = compress(&src, &dest, fmt, lvl, rar, pr);
                        if r.is_err() { let _ = fs::remove_file(&dest); }
                        r?;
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
            .with_inner_size([980.0, 640.0])
            .with_min_inner_size([760.0, 480.0])
            .with_drag_and_drop(true)
            .with_icon(egui::IconData { rgba: icon::rgba(64), width: 64, height: 64 }),
        ..Default::default()
    };
    eframe::run_native(APP_NAME, opts, Box::new(|cc| {
        setup_style(&cc.egui_ctx);
        Ok(Box::new(App::new()))
    }))
}
