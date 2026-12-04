// Icono generado por codigo (sin archivos externos).
// Lo usan build.rs (.ico incrustado en el .exe) y main.rs (icono de la ventana).
fn cov(d: f32, edge: f32) -> f32 {
    (edge - d + 0.5).clamp(0.0, 1.0)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

pub fn rgba(n: u32) -> Vec<u8> {
    let mut px = vec![0u8; (n * n * 4) as usize];
    let nf = n as f32;
    let c = nf / 2.0;
    let r = nf * 0.22;
    for y in 0..n {
        for x in 0..n {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let dx = ((fx - c).abs() - (c - r)).max(0.0);
            let dy = ((fy - c).abs() - (c - r)).max(0.0);
            let alpha = cov((dx * dx + dy * dy).sqrt(), r);
            if alpha <= 0.0 {
                continue;
            }
            let t = (fx + fy) / (2.0 * nf);
            let mut col = mix([110.0, 70.0, 235.0], [30.0, 175.0, 235.0], t);
            let d = ((fx - c).powi(2) + (fy - c).powi(2)).sqrt();
            let disc = cov(d, nf * 0.36) * (1.0 - cov(d, nf * 0.09));
            col = mix(col, [244.0, 247.0, 255.0], disc);
            let rim = cov(d, nf * 0.36) * (1.0 - cov(d, nf * 0.31));
            col = mix(col, [170.0, 190.0, 235.0], rim);
            let hub = cov(d, nf * 0.17) * (1.0 - cov(d, nf * 0.09));
            col = mix(col, [205.0, 215.0, 245.0], hub);
            let i = ((y * n + x) * 4) as usize;
            px[i] = col[0] as u8;
            px[i + 1] = col[1] as u8;
            px[i + 2] = col[2] as u8;
            px[i + 3] = (alpha * 255.0) as u8;
        }
    }
    px
}
