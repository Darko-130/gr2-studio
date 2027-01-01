# GR2 Studio

[English](README.md) · **Deutsch**

GR2-Dateien ansehen, abspielen und mit Blender austauschen. Läuft unter Linux und Windows.

![GR2 Studio mit einem Metin2-Krieger](shots/warrior.jpg)

- 3D-Ansicht mit Animationen, Texturen, Drahtgitter und Skelett
- Alle Daten einer GR2-Datei durchsuchen
- Speichern als GR2 (Version 7) oder als GLB für Blender
- Blender-Plugin für Import und Export (ab Blender 3.6, Linux und Windows mit 64 Bit)

Die Oberfläche des Programms ist zurzeit auf Deutsch.

## Screenshots

| | |
|---|---|
| ![Metin2-Sura mit mehreren geladenen Animationen](shots/sura.jpg)<br>Metin2-Sura mit mehreren geladenen Animationen | ![Metin2-Ninja beim Laufen](shots/ninja.jpg)<br>Metin2-Ninja beim Laufen |
| ![Metin2-Schamanin](shots/shaman.jpg)<br>Metin2-Schamanin | ![Metin2-Feuertiger beim Laufen](shots/tiger.jpg)<br>Metin2-Feuertiger beim Laufen |
| ![Metin2-Löwe](shots/lion.jpg)<br>Metin2-Löwe | ![Metin2-Pferd](shots/horse.jpg)<br>Metin2-Pferd |
| ![Textur mit der Netz-Abwicklung darüber](shots/texture.jpg)<br>Textur mit der Netz-Abwicklung darüber | ![Skelett, Knochennamen und Drahtgitter](shots/skeleton.jpg)<br>Skelett, Knochennamen und Drahtgitter |
| ![Die mitgelieferte Beispielfigur](shots/main.png)<br>Die mitgelieferte Beispielfigur | |

Die Modelle und Texturen aus Metin2 sind nur auf diesen Bildern zu sehen. Sie gehören nicht zu diesem Repo, die Rechte liegen bei ihren jeweiligen Inhabern.

## Starten

Braucht [Rust](https://rustup.rs).

```bash
cargo run --release
```

`cargo run --release -- --help` zeigt die Aufrufe ohne Fenster.

## Blender-Plugin

Im Programm „Plugin einrichten …“ oder „Plugin als ZIP …“ wählen.
Danach in Blender unter Bearbeiten > Einstellungen > Add-ons „GR2 Studio“ einschalten.

So baust du die Bibliotheken des Plugins für Linux und Windows neu (braucht mingw-w64):

```bash
./packaging/plugin-libs.sh
```

## AppImage bauen

Braucht `mksquashfs`. Das Ergebnis liegt danach in `dist/`.

```bash
./packaging/appimage.sh
```

## Tests

```bash
cargo test
```

## Mehr

Aufbau des Dateiformats und Herkunft der Werte: [MECHANICS.de.md](MECHANICS.de.md)

`packaging/runtime-x86_64` stammt aus [AppImage/type2-runtime](https://github.com/AppImage/type2-runtime) (MIT-Lizenz).

Dies ist ein unabhängiges Projekt ohne Verbindung zu den Herstellern von Granny 3D oder Blender. Das gilt auch für Metin2 und dessen Herausgeber.
