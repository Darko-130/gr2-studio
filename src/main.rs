//! GR2 Studio: GR2-Dateien ansehen, abspielen und mit Blender austauschen.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;

use std::path::PathBuf;

const HELP: &str = "GR2 Studio
Aufruf: gr2-studio [Dateien …]
  --screenshot <bild.png>   Fenster öffnen, Bild speichern, beenden
  --ansicht <texturen|daten|skelett>  mit dieser Ansicht starten
  --kamera <Grad[,Zoom]>    Blickrichtung zu Beginn, z. B. 180,1.4
  --blender <datei.glb>     GR2-Dateien für Blender speichern, ohne Fenster
  --plugin-zip <datei.zip>  Blender-Plugin speichern, ohne Fenster
  --beispiel <datei.gr2>    Beispielfigur speichern, ohne Fenster";

fn main() {
    let mut files = Vec::new();
    let mut options = app::StartOptions::default();
    let mut convert = None;
    let mut args = std::env::args_os().skip(1);
    let fail = |text: &str| -> ! {
        eprintln!("{text}");
        std::process::exit(2);
    };
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--screenshot") => match args.next() {
                Some(p) => options.screenshot = Some(PathBuf::from(p)),
                None => fail("--screenshot braucht einen Dateinamen."),
            },
            Some("--ansicht") => options.start_view(args.next().unwrap_or_default().to_str().unwrap_or_default()),
            Some("--kamera") => {
                if !options.start_camera(args.next().unwrap_or_default().to_str().unwrap_or_default()) {
                    fail("--kamera braucht eine Zahl in Grad, z. B. 180 oder 180,1.4.");
                }
            }
            Some("--blender") => match args.next() {
                Some(p) => convert = Some(PathBuf::from(p)),
                None => fail("--blender braucht einen Dateinamen."),
            },
            Some(which @ ("--plugin-zip" | "--beispiel")) => {
                let Some(p) = args.next() else { fail(&format!("{which} braucht einen Dateinamen.")) };
                let data = if which == "--beispiel" { app::demo_file() } else { app::plugin::zip() };
                match std::fs::write(&p, data) {
                    Ok(()) => return println!("Gespeichert: {}", PathBuf::from(p).display()),
                    Err(e) => fail(&format!("Nicht gespeichert: {e}")),
                }
            }
            Some("--help" | "-h") => return println!("{HELP}"),
            // Schalter des Originals: Animationen und Modelle erkennt das Programm selbst.
            Some("-animation" | "-model") => {}
            _ => files.push(PathBuf::from(a)),
        }
    }
    if let Some(target) = convert {
        match app::convert(&files, &target) {
            Ok(text) => return println!("{text}"),
            Err(e) => fail(&format!("Nicht gespeichert: {e}")),
        }
    }
    if let Err(e) = app::run(files, options) {
        fail(&format!("Das Fenster konnte nicht geöffnet werden: {e}"));
    }
}
