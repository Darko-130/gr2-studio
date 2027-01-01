//! Symbol und Startmenü-Eintrag (nur Linux; angelegt erst auf Klick).

use std::io;
use std::path::{Path, PathBuf};

const SVG: &[u8] = include_bytes!("../../icon/gr2-studio.svg");
pub const PNG: &[u8] = include_bytes!("../../icon/gr2-studio.png");

/// Ordner für Programme des angemeldeten Benutzers, meist „~/.local/share“.
fn data_folder() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// Trägt das laufende Programm mit seinem Symbol ins Startmenü ein.
pub fn install() -> io::Result<()> {
    let base = data_folder().ok_or_else(|| io::Error::other("Der Benutzerordner ist unbekannt."))?;
    install_into(&base, &program()?)
}

/// Aus einer AppImage heraus die AppImage selbst: Ihr Inhalt liegt nur
/// eingehängt in einem Ordner, der nach dem Beenden verschwindet.
fn program() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let (image, folder) = (std::env::var_os("APPIMAGE"), std::env::var_os("APPDIR"));
    Ok(match (image, folder) {
        (Some(image), Some(folder)) if exe.starts_with(&folder) => image.into(),
        _ => exe,
    })
}

pub fn install_into(base: &Path, program: &Path) -> io::Result<()> {
    let program = program.to_str().ok_or_else(|| io::Error::other("Der Programmpfad enthält unlesbare Zeichen."))?;
    let icons = base.join("icons/hicolor/scalable/apps");
    let entries = base.join("applications");
    std::fs::create_dir_all(&icons)?;
    std::fs::create_dir_all(&entries)?;
    let icon = icons.join("gr2-studio.svg");
    std::fs::write(&icon, SVG)?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=GR2 Studio\n\
         Comment=GR2-Dateien ansehen, abspielen und mit Blender austauschen\n\
         Exec={} %F\nIcon={}\nTerminal=false\nCategories=Graphics;3DGraphics;\n\
         StartupWMClass=gr2-studio\n",
        quoted(program),
        icon.display().to_string().replace('\\', "\\\\"),
    );
    std::fs::write(entries.join("gr2-studio.desktop"), entry)
}

/// Pfad für die Exec-Zeile: erst für die Anführungszeichen maskieren, dann
/// gelten für die ganze Zeile noch einmal doppelte Rückstriche.
fn quoted(path: &str) -> String {
    let mut s = String::from("\"");
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => s.extend(['\\', c]),
            '%' => s.push_str("%%"),
            _ => s.push(c),
        }
    }
    s.push('"');
    s.replace('\\', "\\\\")
}
