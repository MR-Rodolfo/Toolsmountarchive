// Creador de ISO 9660 + Joliet (nativo, sin dependencias).
// Joliet permite nombres largos y unicode; Windows las monta sin problema.
use crate::{copy_prog, es, Item, Prog};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const SEC: usize = 2048;
const MAX_FILE: u64 = 0xFFFF_FFFF;

struct N {
    iso: String,
    jol: Vec<u16>,
    dir: bool,
    size: u64,
    src: Option<PathBuf>,
    kids: Vec<usize>,
    parent: usize,
    data: u64,
    lba: [u64; 2],
    len: [u64; 2],
}

// ---------------------------------------------------------------- nombres

fn iso_d(s: &str, max: usize) -> String {
    s.chars()
        .map(|c| {
            let u = c.to_ascii_uppercase();
            if u.is_ascii_uppercase() || u.is_ascii_digit() || u == '_' { u } else { '_' }
        })
        .take(max)
        .collect()
}

fn iso_name(name: &str, dir: bool, used: &mut HashSet<String>) -> String {
    let (stem, ext) = if dir {
        (name, "")
    } else {
        match name.rfind('.') {
            Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
            _ => (name, ""),
        }
    };
    let stem = {
        let s = iso_d(stem, 8);
        if s.is_empty() { "_".to_string() } else { s }
    };
    let ext = iso_d(ext, 3);
    let mut n = 0usize;
    loop {
        let st = if n == 0 {
            stem.clone()
        } else {
            let t = format!("~{n}");
            format!("{}{}", &stem[..stem.len().min(8usize.saturating_sub(t.len()))], t)
        };
        let full = if dir { st } else { format!("{st}.{ext}") };
        if used.insert(full.clone()) {
            return if dir { full } else { format!("{full};1") };
        }
        n += 1;
    }
}

fn jol_clean(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if c.is_control() || "*/:;?\\\"<>|".contains(c) { '_' } else { c })
        .collect();
    if s.is_empty() { s.push('_'); }
    s
}

fn split_ext(s: &str) -> (&str, &str) {
    match s.rfind('.') {
        Some(i) if i > 0 && s.len() - i <= 10 => (&s[..i], &s[i..]),
        _ => (s, ""),
    }
}

// stem + tail, recortando el stem para no pasar de 64 unidades UTF-16 (limite de Joliet)
fn jol_make(stem: &str, tail: &str) -> String {
    let room = 64usize.saturating_sub(tail.encode_utf16().count());
    let mut out = String::new();
    let mut n = 0usize;
    for c in stem.chars() {
        let l = c.len_utf16();
        if n + l > room { break; }
        out.push(c);
        n += l;
    }
    out.push_str(tail);
    out
}

fn unique_j(name: &str, used: &mut HashSet<String>) -> String {
    let base = jol_clean(name);
    let (stem, ext) = split_ext(&base);
    let mut n = 0u32;
    loop {
        let tail = if n == 0 { ext.to_string() } else { format!("_{n}{ext}") };
        let cand = jol_make(stem, &tail);
        if used.insert(cand.to_lowercase()) { return cand; }
        n += 1;
    }
}

fn nb(n: &N, t: usize) -> Vec<u8> {
    if t == 0 { n.iso.as_bytes().to_vec() } else { n.jol.iter().flat_map(|u| u.to_be_bytes()).collect() }
}

// ---------------------------------------------------------------- arbol

fn build(items: &[Item]) -> Result<Vec<N>, String> {
    let mut nodes = vec![N { iso: String::new(), jol: vec![], dir: true, size: 0, src: None, kids: vec![], parent: 0, data: 0, lba: [0; 2], len: [0; 2] }];
    let mut ui: Vec<HashSet<String>> = vec![HashSet::new()];
    let mut uj: Vec<HashSet<String>> = vec![HashSet::new()];
    let mut map: HashMap<String, usize> = HashMap::new();
    for it in items {
        if !it.dir && it.size > MAX_FILE {
            return Err(format!("'{}' pesa 4 GB o mas: el formato ISO 9660 no lo soporta", it.name));
        }
        let (pp, base) = match it.name.rfind('/') {
            Some(i) => (&it.name[..i], &it.name[i + 1..]),
            None => ("", &it.name[..]),
        };
        if base.is_empty() { continue; }
        let parent = if pp.is_empty() { 0 } else { map.get(pp).copied().unwrap_or(0) };
        let jn = unique_j(base, &mut uj[parent]);
        let isn = iso_name(base, it.dir, &mut ui[parent]);
        let id = nodes.len();
        nodes.push(N {
            iso: isn,
            jol: jn.encode_utf16().collect(),
            dir: it.dir,
            size: if it.dir { 0 } else { it.size },
            src: if it.dir { None } else { Some(it.path.clone()) },
            kids: vec![],
            parent,
            data: 0,
            lba: [0; 2],
            len: [0; 2],
        });
        nodes[parent].kids.push(id);
        ui.push(HashSet::new());
        uj.push(HashSet::new());
        if it.dir { map.insert(it.name.clone(), id); }
    }
    Ok(nodes)
}

// Carpetas en orden de tabla de rutas (por niveles) con sus hijos ordenados por nombre.
fn tree_order(nodes: &[N], t: usize) -> Vec<(usize, Vec<usize>)> {
    let mut out = vec![];
    let mut q = VecDeque::new();
    q.push_back(0usize);
    while let Some(d) = q.pop_front() {
        let mut k = nodes[d].kids.clone();
        if t == 0 {
            k.sort_by(|&a, &b| nodes[a].iso.cmp(&nodes[b].iso));
        } else {
            k.sort_by(|&a, &b| nodes[a].jol.cmp(&nodes[b].jol));
        }
        for &c in &k {
            if nodes[c].dir { q.push_back(c); }
        }
        out.push((d, k));
    }
    out
}

// ---------------------------------------------------------------- estructuras binarias

fn rec_len(nl: usize) -> usize {
    let l = 33 + nl;
    l + (l & 1)
}

fn put(out: &mut Vec<u8>, name: &[u8], lba: u64, len: u64, dir: bool, date: [u8; 7]) {
    let l = rec_len(name.len());
    let s = out.len();
    out.resize(s + l, 0);
    let r = &mut out[s..];
    let (lba, len) = (lba as u32, len as u32);
    r[0] = l as u8;
    r[2..6].copy_from_slice(&lba.to_le_bytes());
    r[6..10].copy_from_slice(&lba.to_be_bytes());
    r[10..14].copy_from_slice(&len.to_le_bytes());
    r[14..18].copy_from_slice(&len.to_be_bytes());
    r[18..25].copy_from_slice(&date);
    r[25] = if dir { 2 } else { 0 };
    r[28..30].copy_from_slice(&1u16.to_le_bytes());
    r[30..32].copy_from_slice(&1u16.to_be_bytes());
    r[32] = name.len() as u8;
    r[33..33 + name.len()].copy_from_slice(name);
}

fn dir_bytes(nodes: &[N], t: usize, d: usize, kids: &[usize], date: [u8; 7]) -> Vec<u8> {
    let mut out = Vec::new();
    let me = &nodes[d];
    let par = &nodes[if d == 0 { 0 } else { me.parent }];
    put(&mut out, &[0], me.lba[t], me.len[t], true, date);
    put(&mut out, &[1], par.lba[t], par.len[t], true, date);
    for &c in kids {
        let n = &nodes[c];
        let name = nb(n, t);
        let l = rec_len(name.len());
        if out.len() % SEC + l > SEC {
            out.resize((out.len() / SEC + 1) * SEC, 0);
        }
        if n.dir {
            put(&mut out, &name, n.lba[t], n.len[t], true, date);
        } else {
            put(&mut out, &name, n.data, n.size, false, date);
        }
    }
    out.resize(out.len().div_ceil(SEC) * SEC, 0);
    out
}

fn path_table(nodes: &[N], ord: &[(usize, Vec<usize>)], t: usize, big: bool) -> Vec<u8> {
    let mut num = vec![0usize; nodes.len()];
    for (i, (d, _)) in ord.iter().enumerate() { num[*d] = i + 1; }
    let mut out = Vec::new();
    for (d, _) in ord {
        let n = &nodes[*d];
        let name = if *d == 0 { vec![0u8] } else { nb(n, t) };
        let par = (if *d == 0 { 1usize } else { num[n.parent] }) as u16;
        let lba = n.lba[t] as u32;
        out.push(name.len() as u8);
        out.push(0);
        if big {
            out.extend_from_slice(&lba.to_be_bytes());
            out.extend_from_slice(&par.to_be_bytes());
        } else {
            out.extend_from_slice(&lba.to_le_bytes());
            out.extend_from_slice(&par.to_le_bytes());
        }
        out.extend_from_slice(&name);
        if name.len() % 2 == 1 { out.push(0); }
    }
    out
}

fn both32(s: &mut [u8], o: usize, v: u32) {
    s[o..o + 4].copy_from_slice(&v.to_le_bytes());
    s[o + 4..o + 8].copy_from_slice(&v.to_be_bytes());
}

// t = 0: descriptor primario (ISO 9660). t = 1: suplementario (Joliet).
#[allow(clippy::too_many_arguments)]
fn vd(t: usize, nodes: &[N], label: &str, total: u64, pt_size: usize, ptl: u64, ptm: u64, date: [u8; 7], now: &[u8; 17]) -> Vec<u8> {
    let mut s = vec![0u8; SEC];
    s[0] = if t == 0 { 1 } else { 2 };
    s[1..6].copy_from_slice(b"CD001");
    s[6] = 1;
    if t == 0 {
        s[8..813].fill(b' ');
        let v = iso_d(label, 32);
        s[40..40 + v.len()].copy_from_slice(v.as_bytes());
    } else {
        for i in (8..813).step_by(2) {
            s[i] = 0;
            s[i + 1] = 0x20;
        }
        let mut i = 40;
        for u in label.encode_utf16().take(16) {
            s[i..i + 2].copy_from_slice(&u.to_be_bytes());
            i += 2;
        }
        s[88..91].copy_from_slice(b"%/E");
    }
    both32(&mut s, 80, total as u32);
    for o in [120usize, 124] {
        s[o..o + 2].copy_from_slice(&1u16.to_le_bytes());
        s[o + 2..o + 4].copy_from_slice(&1u16.to_be_bytes());
    }
    s[128..130].copy_from_slice(&2048u16.to_le_bytes());
    s[130..132].copy_from_slice(&2048u16.to_be_bytes());
    both32(&mut s, 132, pt_size as u32);
    s[140..144].copy_from_slice(&(ptl as u32).to_le_bytes());
    s[148..152].copy_from_slice(&(ptm as u32).to_be_bytes());
    let mut rr = Vec::new();
    put(&mut rr, &[0], nodes[0].lba[t], nodes[0].len[t], true, date);
    s[156..190].copy_from_slice(&rr);
    s[813..830].copy_from_slice(now);
    s[830..847].copy_from_slice(now);
    let mut zero = [b'0'; 17];
    zero[16] = 0;
    s[847..864].copy_from_slice(&zero);
    s[864..881].copy_from_slice(&zero);
    s[881] = 1;
    s
}

// ---------------------------------------------------------------- fecha

fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

fn stamps() -> ([u8; 7], [u8; 17]) {
    let secs = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (y, m, d) = civil(secs.div_euclid(86_400));
    let r = secs.rem_euclid(86_400);
    let (h, mi, s) = (r / 3600, r % 3600 / 60, r % 60);
    let date = [(y - 1900).clamp(0, 255) as u8, m as u8, d as u8, h as u8, mi as u8, s as u8, 0];
    let txt = format!("{y:04}{m:02}{d:02}{h:02}{mi:02}{s:02}00");
    let mut now = [0u8; 17];
    now[..16].copy_from_slice(txt.as_bytes());
    (date, now)
}

fn zeros<W: Write>(w: &mut W, mut n: u64) -> Result<(), String> {
    let z = [0u8; 65_536];
    while n > 0 {
        let c = n.min(65_536) as usize;
        w.write_all(&z[..c]).map_err(es)?;
        n -= c as u64;
    }
    Ok(())
}

// ---------------------------------------------------------------- principal

/// Crea una ISO (ISO 9660 + Joliet) en `dest` con los elementos de `items`.
/// El llamador debe poner `p.total` = suma de tamanos de archivos para la barra de progreso.
pub fn write_iso(items: &[Item], dest: &Path, label: &str, p: &Prog) -> Result<(), String> {
    let label = if label.trim().is_empty() { "ISO" } else { label };
    let mut nodes = build(items)?;
    let (date, now) = stamps();
    let ord = [tree_order(&nodes, 0), tree_order(&nodes, 1)];
    for o in &ord {
        if o.len() > 65_535 { return Err("Demasiadas carpetas para una ISO".into()); }
    }

    // tamano de cada carpeta
    for t in 0..2 {
        for (d, k) in &ord[t] {
            let n = dir_bytes(&nodes, t, *d, k, date).len() as u64;
            nodes[*d].len[t] = n;
        }
    }
    let pts = [path_table(&nodes, &ord[0], 0, false).len(), path_table(&nodes, &ord[1], 1, false).len()];

    // reparto de sectores
    let sec = |n: u64| n.div_ceil(2048);
    let mut lba = 19u64;
    let (mut ptl, mut ptm) = ([0u64; 2], [0u64; 2]);
    for t in 0..2 {
        ptl[t] = lba;
        lba += sec(pts[t] as u64);
        ptm[t] = lba;
        lba += sec(pts[t] as u64);
    }
    for t in 0..2 {
        for (d, _) in &ord[t] {
            nodes[*d].lba[t] = lba;
            lba += nodes[*d].len[t] / 2048;
        }
    }
    let mut files: Vec<usize> = vec![];
    for (_, k) in &ord[0] {
        for &c in k {
            if !nodes[c].dir {
                nodes[c].data = lba;
                lba += sec(nodes[c].size);
                files.push(c);
            }
        }
    }
    if lba > u32::MAX as u64 { return Err("La ISO resultante es demasiado grande".into()); }

    // escritura
    let mut w = BufWriter::with_capacity(1 << 20, File::create(dest).map_err(es)?);
    w.write_all(&vec![0u8; 16 * SEC]).map_err(es)?;
    for t in 0..2 {
        w.write_all(&vd(t, &nodes, label, lba, pts[t], ptl[t], ptm[t], date, &now)).map_err(es)?;
    }
    let mut term = vec![0u8; SEC];
    term[0] = 255;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 1;
    w.write_all(&term).map_err(es)?;
    for t in 0..2 {
        for big in [false, true] {
            let mut b = path_table(&nodes, &ord[t], t, big);
            b.resize(b.len().div_ceil(SEC) * SEC, 0);
            w.write_all(&b).map_err(es)?;
        }
    }
    for t in 0..2 {
        for (d, k) in &ord[t] {
            w.write_all(&dir_bytes(&nodes, t, *d, k, date)).map_err(es)?;
        }
    }
    for &c in &files {
        if p.cancelled() { return Err("Cancelado".into()); }
        let n = &nodes[c];
        p.say(&String::from_utf16_lossy(&n.jol));
        let f = File::open(n.src.as_ref().ok_or("Archivo sin origen")?).map_err(es)?;
        let mut r = f.take(n.size);
        let got = copy_prog(&mut r, &mut w, p).map_err(es)?;
        // rellena hasta el limite del sector (y cubre el caso de un archivo que cambio de tamano)
        zeros(&mut w, sec(n.size) * 2048 - got)?;
    }
    w.flush().map_err(es)?;
    Ok(())
}
