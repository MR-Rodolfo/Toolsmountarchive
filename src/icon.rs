// Icono generado por codigo (sin archivos externos). Lo usan build.rs (.ico del .exe) y la ventana.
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
            let i = ((y * n + x) * 4) as usize;
            if (dx * dx + dy * dy).sqrt() > r {
                continue; // transparente fuera del cuadrado redondeado
            }
            let t = (fx + fy) / (2.0 * nf);
            let mut col = [
                (88.0 + (20.0 - 88.0) * t) as u8,
                (60.0 + (170.0 - 60.0) * t) as u8,
                (230.0 + (230.0 - 230.0) * t) as u8,
            ];
            let d = ((fx - c).powi(2) + (fy - c).powi(2)).sqrt();
            if d <= nf * 0.34 && d >= nf * 0.08 {
                col = if d >= nf * 0.30 { [190, 205, 235] } else { [245, 248, 255] };
            }
            px[i] = col[0];
            px[i + 1] = col[1];
            px[i + 2] = col[2];
            px[i + 3] = 255;
        }
    }
    px
}
