//! Texturen: Rohdaten mit beliebiger Bitaufteilung, S3TC (DXT1/3/5) und YCoCg.

use super::container::Obj;

#[derive(Clone, Default)]
pub struct Texture {
    pub name: String,
    pub width: usize,
    pub height: usize,
    pub encoding: &'static str,
    /// RGBA, 8 Bit je Kanal; leer, wenn das Format nicht lesbar ist.
    pub rgba: Vec<u8>,
    pub note: String,
    /// Gesetzt, wenn das Bild nicht in der GR2-Datei steckt, sondern daneben lag.
    pub file: Option<std::path::PathBuf>,
}

impl Texture {
    pub fn read(o: &Obj) -> Texture {
        let width = o.int("Width").unwrap_or(0).clamp(0, 16384) as usize;
        let height = o.int("Height").unwrap_or(0).clamp(0, 16384) as usize;
        let sub = o.int("SubFormat").unwrap_or(0);
        let encoding = o.int("Encoding").unwrap_or(0);
        let mut t = Texture {
            name: o.text("FromFileName"),
            width,
            height,
            encoding: match encoding {
                1 => "Rohdaten",
                2 => "S3TC",
                3 => "Bink",
                4 => "YCoCg",
                _ => "eigenes Format",
            },
            ..Default::default()
        };
        let level = o.object("Images").and_then(|i| i.object("MIPLevels"));
        let data = level.as_ref().and_then(|l| {
            let f = l.field("PixelBytes").or_else(|| l.field("Pixels"))?;
            let at = f.target()?;
            let n = l.int("PixelByteCount").unwrap_or(f.count() as i64).max(0) as usize;
            o.file.bytes(at, n)
        });
        let Some(data) = data else {
            t.note = "Die Datei enthält für diese Textur keine Bilddaten.".into();
            return t;
        };
        if width == 0 || height == 0 {
            return t;
        }
        let stride = level.and_then(|l| l.int("Stride")).unwrap_or(0).max(0) as usize;
        let pixels = match encoding {
            1 => o.object("Layout").and_then(|l| raw(data, width, height, stride, &l)),
            2 => s3tc(data, width, height, sub),
            4 => s3tc(data, width, height, 3).map(ycocg),
            3 => {
                t.note = "Bink-gepackte Texturen kann dieses Programm nicht entpacken.".into();
                None
            }
            _ => None,
        };
        match pixels {
            Some(p) => t.rgba = p,
            None if t.note.is_empty() => t.note = "Dieses Bildformat wird nicht unterstützt.".into(),
            None => {}
        }
        t
    }
}

fn raw(data: &[u8], w: usize, h: usize, stride: usize, layout: &Obj) -> Option<Vec<u8>> {
    let bpp = layout.int("BytesPerPixel")? as usize;
    let nums = |n: &str| -> Vec<u32> {
        layout.field(n).map(|f| f.numbers().iter().map(|v| *v as u32).collect()).unwrap_or_default()
    };
    let (shift, bits) = (nums("ShiftForComponent"), nums("BitsForComponent"));
    if !(1..=4).contains(&bpp) || shift.len() != 4 || bits.len() != 4 {
        return None;
    }
    if shift.iter().chain(&bits).any(|&v| v > 32) {
        return None;
    }
    let stride = if stride >= w * bpp { stride } else { w * bpp };
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = data.get(y * stride..y * stride + w * bpp)?;
        for px in row.chunks_exact(bpp) {
            let v = px.iter().enumerate().fold(0u64, |a, (i, b)| a | (*b as u64) << (8 * i));
            for c in 0..4 {
                out.push(if bits[c] == 0 {
                    if c == 3 { 255 } else { 0 }
                } else {
                    let max = (1u64 << bits[c]) - 1;
                    ((v >> shift[c] & max) * 255 / max) as u8
                });
            }
        }
    }
    Some(out)
}

fn rgb565(c: u16) -> [i32; 3] {
    let (r, g, b) = ((c >> 11) as i32, (c >> 5 & 63) as i32, (c & 31) as i32);
    [r * 255 / 31, g * 255 / 63, b * 255 / 31]
}

/// `format`: 0 = DXT1, 1 = DXT1 mit Durchsicht, 2 = DXT3, 3 = DXT5.
pub fn s3tc(data: &[u8], w: usize, h: usize, format: i64) -> Option<Vec<u8>> {
    let block = match format {
        0 | 1 => 8,
        2 | 3 => 16,
        _ => return None,
    };
    let (bw, bh) = (w.div_ceil(4), h.div_ceil(4));
    if data.len() < bw * bh * block {
        return None;
    }
    let mut out = vec![0u8; w * h * 4];
    for (i, b) in data.chunks_exact(block).take(bw * bh).enumerate() {
        let color = &b[block - 8..];
        let c0 = u16::from_le_bytes([color[0], color[1]]);
        let c1 = u16::from_le_bytes([color[2], color[3]]);
        let (p, q) = (rgb565(c0), rgb565(c1));
        let four = c0 > c1 || block == 16;
        let mix = |a: i32, b: i32, d: i32| -> [i32; 3] { std::array::from_fn(|k| (p[k] * a + q[k] * b) / d) };
        let palette = if four { [p, q, mix(2, 1, 3), mix(1, 2, 3)] } else { [p, q, mix(1, 1, 2), [0; 3]] };
        let picks = u32::from_le_bytes(color[4..8].try_into().unwrap());
        for k in 0..16 {
            let (x, y) = (i % bw * 4 + k % 4, i / bw * 4 + k / 4);
            if x >= w || y >= h {
                continue;
            }
            let pick = (picks >> (2 * k) & 3) as usize;
            let alpha = match format {
                0 => 255,
                1 => if !four && pick == 3 { 0 } else { 255 },
                2 => (b[k / 2] >> (4 * (k & 1)) & 15) * 17,
                _ => {
                    let bits = b[2..8].iter().rev().fold(0u64, |a, v| a << 8 | *v as u64);
                    let (a0, a1) = (b[0] as u32, b[1] as u32);
                    match (bits >> (3 * k) & 7) as u32 {
                        0 => a0 as u8,
                        1 => a1 as u8,
                        n if a0 > a1 => ((a0 * (8 - n) + a1 * (n - 1)) / 7) as u8,
                        6 => 0,
                        7 => 255,
                        n => ((a0 * (6 - n) + a1 * (n - 1)) / 5) as u8,
                    }
                }
            };
            let rgb = palette[pick];
            let at = (y * w + x) * 4;
            out[at..at + 4].copy_from_slice(&[rgb[0] as u8, rgb[1] as u8, rgb[2] as u8, alpha]);
        }
    }
    Some(out)
}

/// Helligkeit steckt im Alphakanal, die beiden Farbachsen in Rot und Grün.
fn ycocg(mut px: Vec<u8>) -> Vec<u8> {
    for p in px.chunks_exact_mut(4) {
        let (co, cg, y) = (p[0] as f32 - 127.5, p[1] as f32 - 127.5, p[3] as f32);
        let c = |v: f32| v.clamp(0.0, 255.0) as u8;
        p.copy_from_slice(&[c(y + co - cg), c(y + cg), c(y - co - cg), 255]);
    }
    px
}
