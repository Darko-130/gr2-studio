//! Texturen, die nicht in der GR2-Datei stecken, sondern als Bilddatei
//! danebenliegen: suchen und lesen.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Bevorzugte Reihenfolge, falls es ein Bild in mehreren Formaten gibt.
const TYPES: [&str; 6] = ["dds", "png", "tga", "jpg", "jpeg", "bmp"];

fn lower(p: &Path, part: fn(&Path) -> Option<&std::ffi::OsStr>) -> String {
    part(p).map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn rank(p: &Path) -> Option<usize> {
    let ending = lower(p, Path::extension);
    TYPES.iter().position(|t| *t == ending)
}

/// Bestandteile eines Pfads aus der Datei, ohne Laufwerk.
fn parts(name: &str) -> Vec<&str> {
    name.split(['/', '\\']).filter(|p| !p.is_empty() && !p.ends_with(':') && *p != "." && *p != "..").collect()
}

/// Name ohne Endung in Kleinbuchstaben.
fn stem(name: &str) -> String {
    let last = parts(name).pop().unwrap_or_default().to_lowercase();
    last.rsplit_once('.').map_or(last.clone(), |(s, _)| s.to_owned())
}

fn in_folder(folder: &Path, stem: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path());
    entries
        .filter(|p| rank(p).is_some() && lower(p, Path::file_stem) == stem && p.is_file())
        .min_by_key(|p| (rank(p), p.clone()))
}

/// Unterordner ohne Rücksicht auf Groß- und Kleinschreibung.
fn below(folder: &Path, names: &[&str]) -> Option<PathBuf> {
    let mut at = folder.to_owned();
    for name in names {
        let direct = at.join(name);
        at = if direct.is_dir() {
            direct
        } else {
            let wanted = name.to_lowercase();
            let mut entries = std::fs::read_dir(&at).ok()?.flatten().map(|e| e.path());
            entries.find(|p| lower(p, Path::file_name) == wanted && p.is_dir())?
        };
    }
    Some(at)
}

/// Sucht ein Bild zu einer GR2-Datei: im selben Ordner, in üblichen
/// Unterordnern und entlang des in der Datei vermerkten Pfads.
pub fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    let stem = stem(name);
    if stem.is_empty() {
        return None;
    }
    if let Some(p) = in_folder(folder, &stem) {
        return Some(p);
    }
    for sub in ["textures", "texture", "tex", "images"] {
        if let Some(p) = below(folder, &[sub]).and_then(|f| in_folder(&f, &stem)) {
            return Some(p);
        }
    }
    let parts = parts(name);
    let folders = &parts[..parts.len() - 1];
    for up in folder.ancestors().take(8) {
        for from in 0..folders.len() {
            if let Some(p) = below(up, &folders[from..]).and_then(|f| in_folder(&f, &stem)) {
                return Some(p);
            }
        }
    }
    None
}

/// Verzeichnis aller Bilder unterhalb eines Ordners.
pub struct Index(HashMap<String, PathBuf>);

impl Index {
    pub fn new(root: &Path) -> Self {
        let mut found: HashMap<String, PathBuf> = HashMap::new();
        let mut open = vec![(root.to_owned(), 0)];
        let mut budget = 200_000;
        while let Some((folder, depth)) = open.pop() {
            for e in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                budget -= 1;
                if budget == 0 {
                    return Self(found);
                }
                // Verknüpfungen werden nicht verfolgt, sonst drohen Kreise.
                let Ok(kind) = e.file_type() else { continue };
                let path = e.path();
                if kind.is_dir() && depth < 12 {
                    open.push((path, depth + 1));
                } else if kind.is_file() && rank(&path).is_some() {
                    let key = lower(&path, Path::file_stem);
                    let better = found.get(&key).is_none_or(|old| (rank(&path), &path) < (rank(old), old));
                    if better {
                        found.insert(key, path);
                    }
                }
            }
        }
        Self(found)
    }

    pub fn find(&self, name: &str) -> Option<PathBuf> {
        self.0.get(&stem(name)).cloned()
    }
}

pub use reading::{attach, load};

mod reading {
    use super::*;
    use crate::gr2::scene::{Scene, file_name};
    use crate::gr2::texture::{Texture, s3tc};

    /// Ergänzt fehlende Bilder der Szene; liefert die Namen der nicht gefundenen.
    pub fn attach(s: &mut Scene, find: impl Fn(&str) -> Option<PathBuf>) -> Vec<String> {
        for m in &mut s.materials {
            if m.texture.is_none() && !m.image_name.is_empty() {
                let known = s.textures.iter().position(|t| t.name.eq_ignore_ascii_case(&m.image_name));
                m.texture = known.or_else(|| {
                    s.textures.push(Texture { name: m.image_name.clone(), encoding: "Bilddatei", ..Default::default() });
                    Some(s.textures.len() - 1)
                });
            }
        }
        let mut missing = Vec::new();
        for t in &mut s.textures {
            if !t.rgba.is_empty() || t.name.is_empty() {
                continue;
            }
            let name = file_name(&t.name).to_owned();
            match find(&t.name).map(|p| (load(&p), p)) {
                Some((Ok((width, height, rgba)), p)) => {
                    (t.width, t.height, t.rgba) = (width, height, rgba);
                    (t.encoding, t.file) = ("Bilddatei", Some(p));
                    t.note.clear();
                }
                Some((Err(e), _)) => {
                    t.note = format!("Die Bilddatei ist nicht lesbar: {e}");
                    missing.push(name);
                }
                None => {
                    if t.note.is_empty() {
                        t.note = "Die Bilddatei wurde nicht gefunden.".into();
                    }
                    missing.push(name);
                }
            }
        }
        missing.sort();
        missing.dedup();
        missing
    }

    /// Breite, Höhe und RGBA-Bildpunkte.
    pub fn load(path: &Path) -> Result<(usize, usize, Vec<u8>), String> {
        let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
        if size > 512 << 20 {
            return Err("Die Datei ist zu groß.".into());
        }
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        if data.starts_with(b"DDS ") {
            return dds(&data).ok_or_else(|| "Diese DDS-Variante wird nicht unterstützt.".into());
        }
        other(path, &data)
    }

    /// Das Plugin überlässt alle übrigen Formate Blender.
    #[cfg(not(feature = "app"))]
    fn other(_: &Path, _: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
        Err("Dieses Format liest Blender selbst.".into())
    }

    #[cfg(feature = "app")]
    fn other(path: &Path, data: &[u8]) -> Result<(usize, usize, Vec<u8>), String> {
        let format = image::guess_format(data).or_else(|_| image::ImageFormat::from_path(path));
        let format = format.map_err(|e| e.to_string())?;
        let mut reader = image::ImageReader::with_format(std::io::Cursor::new(data), format);
        let mut limits = image::Limits::default();
        (limits.max_image_width, limits.max_image_height) = (Some(16384), Some(16384));
        reader.limits(limits);
        let picture = reader.decode().map_err(|e| e.to_string())?.into_rgba8();
        Ok((picture.width() as usize, picture.height() as usize, picture.into_raw()))
    }

    /// DirectDraw Surface: DXT1–5 und unkomprimierte Farben, größte Stufe.
    pub(super) fn dds(d: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
        let word = |at: usize| d.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let (h, w) = (word(12)? as usize, word(16)? as usize);
        if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
            return None;
        }
        let (flags, code) = (word(80)?, &d[84..88]);
        let mut body = d.get(128..)?;
        if flags & 4 != 0 {
            let format = match code {
                b"DXT1" => 1,
                b"DXT2" | b"DXT3" => 2,
                b"DXT4" | b"DXT5" => 3,
                b"DX10" => {
                    body = d.get(148..)?;
                    match word(128)? {
                        70..=72 => 1,
                        73..=75 => 2,
                        76..=78 => 3,
                        _ => return None,
                    }
                }
                _ => return None,
            };
            return Some((w, h, s3tc(body, w, h, format)?));
        }
        let bytes = word(88)? as usize / 8;
        if !(1..=4).contains(&bytes) || body.len() < w * h * bytes {
            return None;
        }
        let gray = flags & 0x20000 != 0;
        let has_alpha = flags & 3 != 0;
        let red = word(92)?;
        let masks = [red, if gray { red } else { word(96)? }, if gray { red } else { word(100)? }, word(104)?];
        let mut out = Vec::with_capacity(w * h * 4);
        for px in body.chunks_exact(bytes).take(w * h) {
            let v = px.iter().rev().fold(0u32, |a, b| a << 8 | *b as u32);
            for (i, &mask) in masks.iter().enumerate() {
                out.push(match mask {
                    _ if i == 3 && !has_alpha => 255,
                    0 => if i == 3 { 255 } else { 0 },
                    _ => {
                        let shift = mask.trailing_zeros();
                        ((v & mask) >> shift) as u64 * 255 / (mask >> shift) as u64
                    }
                    .min(255) as u8,
                });
            }
        }
        Some((w, h, out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(w: u32, h: u32, flags: u32, code: &[u8; 4], bits: u32, masks: [u32; 4]) -> Vec<u8> {
        let mut d = vec![0u8; 128];
        d[..4].copy_from_slice(b"DDS ");
        let mut put = |at: usize, v: u32| d[at..at + 4].copy_from_slice(&v.to_le_bytes());
        (put(4, 124), put(12, h), put(16, w), put(80, flags), put(88, bits));
        masks.iter().enumerate().for_each(|(i, m)| put(92 + i * 4, *m));
        d[84..88].copy_from_slice(code);
        d
    }

    #[test]
    fn dds_variants() {
        let mut raw = header(2, 1, 0x41, &[0; 4], 32, [0xff0000, 0xff00, 0xff, 0xff000000]);
        raw.extend([10, 20, 30, 40, 50, 60, 70, 80]);
        assert_eq!(reading::dds(&raw), Some((2, 1, vec![30, 20, 10, 40, 70, 60, 50, 80])));
        let mut small = header(1, 1, 0x40, &[0; 4], 16, [0xf800, 0x7e0, 0x1f, 0]);
        small.extend([0x00, 0xf8]);
        assert_eq!(reading::dds(&small), Some((1, 1, vec![255, 0, 0, 255])));
        let mut block = header(4, 4, 4, b"DXT1", 0, [0; 4]);
        block.extend([0xe0, 0x07, 0, 0, 0, 0, 0, 0]);
        let (w, h, px) = reading::dds(&block).unwrap();
        assert_eq!((w, h, &px[..4]), (4, 4, &[0, 255, 0, 255][..]));
        assert_eq!(reading::dds(&block[..130]), None);
    }

    #[test]
    fn finding() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/bilder_test");
        let (model, far) = (root.join("Ymir Work/pc/krieger"), root.join("ymir work/item"));
        std::fs::create_dir_all(&model).unwrap();
        std::fs::create_dir_all(&far).unwrap();
        for p in [model.join("Haut.DDS"), model.join("haut.png"), far.join("klinge.dds")] {
            std::fs::write(p, b"x").unwrap();
        }
        assert_eq!(find(&model, r"D:\alt\HAUT.tga"), Some(model.join("Haut.DDS")));
        assert_eq!(find(&root.join("Ymir Work"), r"d:/ymir work/pc/KRIEGER/haut.dds"), Some(model.join("Haut.DDS")));
        assert_eq!(find(&model, r"d:\ymir work\item\klinge.dds"), Some(far.join("klinge.dds")));
        assert_eq!(find(&model, "fehlt.dds"), None);
        assert_eq!(Index::new(&root).find(r"x:\Klinge.bmp"), Some(far.join("klinge.dds")));
    }
}
