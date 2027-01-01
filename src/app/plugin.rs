//! Das Blender-Plugin steckt fertig im Programm: als ZIP speichern oder in
//! vorhandene Blender-Ordner legen.

use gr2_core::gr2::container::crc32;
use std::path::{Path, PathBuf};

const FOLDER: &str = "gr2_studio";
const FILES: [(&str, &[u8]); 7] = [
    ("__init__.py", include_bytes!("../../blender_plugin/gr2_studio/__init__.py")),
    ("actions.py", include_bytes!("../../blender_plugin/gr2_studio/actions.py")),
    ("core.py", include_bytes!("../../blender_plugin/gr2_studio/core.py")),
    ("exporter.py", include_bytes!("../../blender_plugin/gr2_studio/exporter.py")),
    ("importer.py", include_bytes!("../../blender_plugin/gr2_studio/importer.py")),
    ("lib/gr2_core.dll", include_bytes!("../../blender_plugin/gr2_studio/lib/gr2_core.dll")),
    ("lib/libgr2_core.so", include_bytes!("../../blender_plugin/gr2_studio/lib/libgr2_core.so")),
];

/// ZIP-Archiv ohne Kompression.
pub fn zip() -> Vec<u8> {
    let (mut out, mut directory) = (Vec::new(), Vec::new());
    let short = |v: &mut Vec<u8>, n: u16| v.extend(n.to_le_bytes());
    let long = |v: &mut Vec<u8>, n: u32| v.extend(n.to_le_bytes());
    for (name, data) in FILES {
        let name = format!("{FOLDER}/{name}");
        let at = out.len() as u32;
        // Version, Merkmale, Verfahren, Zeit, Datum (1.1.2026), Prüfsumme, Größen.
        let mut head = Vec::new();
        for n in [20, 0x0800, 0, 0, (46 << 9) | (1 << 5) | 1] {
            short(&mut head, n);
        }
        for n in [crc32(data), data.len() as u32, data.len() as u32] {
            long(&mut head, n);
        }
        short(&mut head, name.len() as u16);
        short(&mut head, 0);

        out.extend(b"PK\x03\x04");
        out.extend(&head);
        out.extend(name.as_bytes());
        out.extend(data);

        directory.extend(b"PK\x01\x02");
        short(&mut directory, 20);
        directory.extend(&head);
        for n in [0, 0, 0] {
            short(&mut directory, n);
        }
        long(&mut directory, 0);
        long(&mut directory, at);
        directory.extend(name.as_bytes());
    }
    let (at, size, count) = (out.len() as u32, directory.len() as u32, FILES.len() as u16);
    out.extend(directory);
    out.extend(b"PK\x05\x06");
    for n in [0, 0, count, count] {
        short(&mut out, n);
    }
    long(&mut out, size);
    long(&mut out, at);
    short(&mut out, 0);
    out
}

/// Einstellungsordner aller gefundenen Blender-Versionen, z. B. „…/blender/4.0“.
pub fn blender_folders() -> Vec<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(|p| PathBuf::from(p).join("Blender Foundation").join("Blender"))
    } else if cfg!(target_os = "macos") {
        None // Für macOS liegt kein passender Rust-Kern bei.
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|p| p.join("blender"))
    };
    let mut found: Vec<PathBuf> = base
        .and_then(|b| std::fs::read_dir(b).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && version(p).is_some_and(|v| v >= (3, 6)))
        .collect();
    found.sort_by_key(|p| version(p));
    found
}

fn version(p: &Path) -> Option<(u32, u32)> {
    let (a, b) = p.file_name()?.to_str()?.split_once('.')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Legt das Plugin in den Ordner einer Blender-Version.
pub fn install(folder: &Path) -> std::io::Result<()> {
    let target = folder.join("scripts").join("addons").join(FOLDER);
    std::fs::create_dir_all(target.join("lib"))?;
    for (name, data) in FILES {
        // Erst daneben schreiben, dann umbenennen: Ein gerade laufendes
        // Blender behält so seine geladene Bibliothek.
        let fresh = target.join(format!("{name}.neu"));
        std::fs::write(&fresh, data)?;
        std::fs::rename(&fresh, target.join(name))?;
    }
    Ok(())
}
