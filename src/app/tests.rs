//! Bedient das Fenster ohne Bildschirm: simulierte Klicks, Ziehen, Dateien.

use super::*;
use egui::{Event, Modifiers, Pos2, RawInput};

struct Bench {
    ctx: egui::Context,
    app: Studio,
    time: f64,
    /// Alle bisherigen Befehle an das Fenster.
    commands: Vec<egui::ViewportCommand>,
}

impl Bench {
    fn new() -> Self {
        let ctx = egui::Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let app = Studio::new(&cc, Vec::new(), StartOptions::default());
        let mut b = Self { ctx, app, time: 0.0, commands: Vec::new() };
        (0..4).for_each(|_| b.step(Vec::new()));
        b
    }

    fn step(&mut self, events: Vec<Event>) {
        self.time += 1.0 / 60.0;
        let screen_rect = Some(egui::Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 820.0)));
        let input = RawInput { screen_rect, time: Some(self.time), events, focused: true, ..Default::default() };
        let app = &mut self.app;
        let mut frame = eframe::Frame::_new_kittest();
        let mut out = self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame));
        // Ohne Bildschirm gibt es niemanden, der Texturen entgegennimmt.
        out.textures_delta.clear();
        self.commands.extend(out.viewport_output.into_values().flat_map(|v| v.commands));
    }

    fn button(&mut self, p: Pos2, button: PointerButton, pressed: bool) {
        self.step(vec![Event::PointerButton { pos: p, button, pressed, modifiers: Modifiers::NONE }]);
    }

    fn click(&mut self, x: f32, y: f32) {
        let p = pos2(x, y);
        self.step(vec![Event::PointerMoved(p)]);
        self.button(p, PointerButton::Primary, true);
        self.button(p, PointerButton::Primary, false);
        self.step(Vec::new());
    }

    fn drag(&mut self, from: Pos2, to: Pos2, button: PointerButton) {
        self.step(vec![Event::PointerMoved(from)]);
        self.button(from, button, true);
        for i in 1..=5 {
            self.step(vec![Event::PointerMoved(from.lerp(to, i as f32 / 5.0))]);
        }
        self.button(to, button, false);
    }
}

#[test]
fn sidebar_and_lists() {
    let mut b = Bench::new();
    assert!(b.app.playing && b.app.play == Some((0, 0)));
    b.click(1180.0, 542.0);
    assert!(b.app.show.wire, "Drahtgitter");
    b.click(1180.0, 598.0);
    assert!(b.app.show.names && b.app.show.bones, "Knochennamen schalten das Skelett ein");
    b.click(1162.0, 390.0);
    assert!(b.app.mode == Mode::Pan, "Verschieben");
    b.click(80.0, 688.0);
    assert!(b.app.play == Some((0, 1)), "Winken");
    b.click(80.0, 688.0);
    assert!(!b.app.playing, "erneutes Klicken hält an");
    b.click(28.0, 554.0);
    assert!(b.app.playing, "Abspielknopf");
    b.click(152.0, 597.0);
    assert!(b.app.list == List::Meshes);
    b.click(20.0, 660.0);
    assert!(!b.app.docs[0].visible[0], "Netz ausblenden");
    b.click(90.0, 660.0);
    assert!(b.app.mesh == Some((0, 0)) && !b.app.docs[0].visible[0], "Netz auswählen");
    b.click(240.0, 597.0);
    b.click(90.0, 688.0);
    assert!(b.app.bone == Some((0, 0, 1)), "Knochen auswählen");
    b.click(345.0, 597.0);
    b.click(40.0, 660.0);
    assert!(b.app.view == View::Textures, "Textur öffnen");
    b.click(738.0, 22.0);
    assert!(b.app.view == View::Data);
}

#[test]
fn window_frame() {
    use egui::{ResizeDirection, ViewportCommand as C};
    let mut b = Bench::new();
    let mut after = |act: &dyn Fn(&mut Bench)| {
        b.commands.clear();
        act(&mut b);
        // Abstand, damit zwei Klicks nicht als Doppelklick zählen.
        b.time += 1.0;
        std::mem::take(&mut b.commands)
    };
    assert_eq!(after(&|b| b.click(1186.0, 22.0)), [C::Minimized(true)]);
    assert_eq!(after(&|b| b.click(1218.0, 22.0)), [C::Maximized(true)]);
    assert_eq!(after(&|b| b.click(1250.0, 22.0)), [C::Close]);
    let pull = |x, y| move |b: &mut Bench| b.drag(pos2(x, y), pos2(x + 30.0, y + 30.0), PointerButton::Primary);
    assert_eq!(after(&pull(350.0, 22.0)), [C::StartDrag]);
    assert_eq!(after(&pull(1278.0, 400.0)), [C::BeginResize(ResizeDirection::East)]);
    assert_eq!(after(&pull(3.0, 3.0)), [C::BeginResize(ResizeDirection::NorthWest)]);
    let twice = |b: &mut Bench| (0..2).for_each(|_| b.click(350.0, 22.0));
    assert_eq!(after(&twice), [C::Maximized(true)]);
}

#[test]
fn camera_and_time() {
    let mut b = Bench::new();
    let before = b.app.camera.clone();
    b.drag(pos2(300.0, 200.0), pos2(400.0, 200.0), PointerButton::Primary);
    assert!((b.app.camera.yaw - before.yaw).abs() > 0.3, "Drehen");
    b.drag(pos2(300.0, 200.0), pos2(400.0, 260.0), PointerButton::Middle);
    assert!(b.app.camera.target.distance(before.target) > 0.05, "Verschieben mit der Mitteltaste");
    b.drag(pos2(100.0, 554.0), pos2(374.0, 554.0), PointerButton::Primary);
    assert!(!b.app.playing && (b.app.time - 0.6).abs() < 0.1, "Zeitleiste: {}", b.app.time);
    let hold = b.app.time;
    b.step(Vec::new());
    assert_eq!(b.app.time, hold);
    b.app.playing = true;
    b.app.looped = false;
    (0..90).for_each(|_| b.step(Vec::new()));
    assert!(!b.app.playing && b.app.time == b.app.duration(), "ohne Schleife bleibt sie am Ende stehen");
}

#[test]
fn opening_files() {
    let mut b = Bench::new();
    let folder = std::env::temp_dir().join(format!("gr2-studio-test-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (good, moves, bad) = (folder.join("figur.gr2"), folder.join("lauf.gr2"), folder.join("kaputt.gr2"));
    std::fs::write(&good, demo::bytes()).unwrap();
    let only = Scene { meshes: vec![], models: vec![], skeletons: vec![], ..demo::scene() };
    std::fs::write(&moves, writer::write(&only)).unwrap();
    std::fs::write(&bad, &demo::bytes()[..5000]).unwrap();

    let ctx = b.ctx.clone();
    b.app.open(&ctx, vec![good.clone()], false);
    assert!(b.app.docs.len() == 1 && b.app.docs[0].title == "figur.gr2");
    b.app.open(&ctx, vec![moves], false);
    assert!(b.app.docs.len() == 2 && b.app.play == Some((1, 0)), "Bewegung ergänzt die Figur");
    b.step(Vec::new());
    let posed = b.app.posed(&b.app.docs[0], &b.app.docs[0].models[0]);
    assert!(posed.len() == 21 && posed[10].x_axis.is_finite());
    b.app.open(&ctx, vec![bad], false);
    assert!(b.app.message.1 && b.app.docs.len() == 2, "Fehlermeldung statt Absturz");
    assert!(same_file(&good, &folder.join(".").join("figur.gr2")));
}

/// Viele Tiere drehen die Wurzel um 90°: einmal in der Startposition des
/// Modells, einmal in der Animation. Beim Abspielen darf nur eine davon zählen.
#[test]
fn animation_brings_its_own_placement() {
    use glam::Quat;
    let mut b = Bench::new();
    let ctx = b.ctx.clone();
    let folder = std::env::temp_dir().join(format!("gr2-studio-lage-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let mut scene = demo::scene();
    let straight = scene.clone();
    scene.models[0].placement.rotation = turn;
    scene.models[0].placement.position = Vec3::Y;
    let path = folder.join("tier.gr2");
    std::fs::write(&path, writer::write(&scene)).unwrap();
    b.app.open(&ctx, vec![path.clone()], false);
    let root = |b: &Bench| b.app.posed(&b.app.docs[0], &b.app.docs[0].models[0])[0];
    b.app.time = 0.0;
    let moving = root(&b);
    b.app.play = None;
    let (_, rest, at) = root(&b).to_scale_rotation_translation();
    assert!(rest.angle_between(turn) < 1e-3 && at.y > 0.9, "ohne Animation zählt das Modell");
    std::fs::write(&path, writer::write(&straight)).unwrap();
    b.app.open(&ctx, vec![path.clone()], false);
    b.app.time = 0.0;
    assert!(moving.abs_diff_eq(root(&b), 1e-4), "mit Animation nur deren Startposition");
    // Eine eigene Startposition der Animation übersteht das Speichern.
    for g in &mut scene.groups {
        g.placement = scene.models[0].placement;
    }
    std::fs::write(&path, writer::write(&scene)).unwrap();
    b.app.open(&ctx, vec![path], false);
    assert_eq!(b.app.docs[0].scene.groups[0].placement, scene.models[0].placement);
}

#[test]
fn menu_entry() {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/menue_test");
    menu::install_into(&base, Path::new("/tmp/Mein Ordner/100% $neu/gr2-studio")).unwrap();
    let text = std::fs::read_to_string(base.join("applications/gr2-studio.desktop")).unwrap();
    assert!(text.contains(r#"Exec="/tmp/Mein Ordner/100%% \\$neu/gr2-studio" %F"#), "{text}");
    assert!(base.join("icons/hicolor/scalable/apps/gr2-studio.svg").is_file());
    let icon = eframe::icon_data::from_png_bytes(menu::PNG).unwrap();
    assert_eq!((icon.width, icon.height), (256, 256));
}

#[test]
fn pictures_beside_the_file() {
    let mut b = Bench::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/textur_test");
    let (near, far) = (root.join("figur"), root.join("bilder/unter"));
    std::fs::create_dir_all(&near).unwrap();
    std::fs::create_dir_all(&far).unwrap();
    // Wie in vielen Spielen: Die Datei nennt nur den Pfad des Bildes.
    let mut scene = demo::scene();
    let original = scene.textures[0].clone();
    let save = |name: &str, folder: &Path, scene: &Scene| {
        let t = &scene.textures[0];
        let mut dds = vec![0u8; 128];
        dds[..4].copy_from_slice(b"DDS ");
        let words = [(4, 124), (12, t.height as u32), (16, t.width as u32), (76, 32), (80, 0x41), (88, 32)];
        let masks = [(92, 0xff), (96, 0xff00), (100, 0xff0000), (104, 0xff000000)];
        for (at, v) in words.into_iter().chain(masks) {
            dds[at..at + 4].copy_from_slice(&v.to_le_bytes());
        }
        dds.extend(&t.rgba);
        std::fs::write(folder.join(name), dds).unwrap();
    };
    save("haut.dds", &near, &scene);
    save("anderes.dds", &far, &scene);
    let ctx = b.ctx.clone();
    for (name, picture, direct) in [("nah.gr2", "haut.dds", true), ("fern.gr2", "anderes.dds", false)] {
        scene.textures[0].name = format!("d:\\ymir work\\pc\\{picture}");
        scene.textures[0].file = Some(PathBuf::new());
        let path = near.join(name);
        std::fs::write(&path, writer::write(&scene)).unwrap();
        b.app.open(&ctx, vec![path], false);
        assert_eq!(!b.app.docs[0].scene.textures[0].rgba.is_empty(), direct, "{name}");
        if !direct {
            assert!(b.app.message.0.contains(picture), "{}", b.app.message.0);
            b.app.add_pictures(&ctx, &root.join("bilder"));
        }
        assert!(b.app.docs[0].scene.textures[0].rgba == original.rgba, "{name}");
        assert!(b.app.docs[0].pictures[0].is_some());
        let glb = near.join("figur.glb");
        b.app.save_blender(glb.clone());
        assert!(!b.app.message.1 && !b.app.message.0.contains("Hinweis"), "{}", b.app.message.0);
        let bytes = std::fs::read(&glb).unwrap();
        let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let info = std::str::from_utf8(&bytes[20..20 + length]).unwrap();
        assert!(info.contains("image/png") && info.contains("Winken") && info.contains("baseColorTexture"));
    }
}
