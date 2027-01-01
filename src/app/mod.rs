//! Das Programmfenster: 3D-Ansicht, Texturen, Detailansicht, Listen, Leiste.

mod data;
mod demo;
mod frame;
mod look;
mod menu;
pub mod plugin;
mod render;
#[cfg(test)]
mod tests;

use eframe::{egui_glow, glow};
use egui::{Align2, Color32, FontId, Key, Panel, PointerButton, RichText, Sense, Stroke, Ui, pos2, vec2};
use glam::{Mat4, Vec3};
use gr2_core::gltf;
use gr2_core::gr2::pictures;
use gr2_core::gr2::pose::{self, Clock};
use gr2_core::gr2::scene::{Model, Scene, file_name};
use gr2_core::gr2::{container::GrFile, writer};
use look::{decimal, number};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};

struct Doc {
    title: String,
    path: Option<PathBuf>,
    size: usize,
    file: GrFile,
    scene: Scene,
    models: Vec<Model>,
    visible: Vec<bool>,
    /// Regler je Netz und Form.
    morphs: Vec<Vec<f32>>,
    pictures: Vec<Option<egui::TextureHandle>>,
    /// Nummer der ersten Textur auf der Grafikkarte.
    first_texture: u64,
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Scene,
    Textures,
    Data,
}

#[derive(Clone, Copy, PartialEq)]
enum List {
    Overview,
    Meshes,
    Bones,
    Animations,
    Textures,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Orbit,
    Pan,
    Zoom,
}

enum Chosen {
    Open(Vec<PathBuf>, bool),
    SaveGr2(PathBuf),
    SavePlugin(PathBuf),
    SaveBlender(PathBuf),
    Pictures(PathBuf),
}

struct Toggles {
    texture: bool,
    solid: bool,
    wire: bool,
    bones: bool,
    names: bool,
    floor: bool,
}

pub struct Studio {
    docs: Vec<Doc>,
    /// Laufende Animation: Datei und Nummer.
    play: Option<(usize, usize)>,
    time: f32,
    playing: bool,
    looped: bool,
    speed: f32,
    camera: render::Camera,
    mode: Mode,
    show: Toggles,
    view: View,
    list: List,
    mesh: Option<(usize, usize)>,
    bone: Option<(usize, usize, usize)>,
    texture: (usize, usize),
    texture_zoom: f32,
    texture_shift: egui::Vec2,
    show_uv: bool,
    show_alpha: bool,
    data: data::DataView,
    hint: String,
    message: (String, bool),
    fit_next: bool,
    /// Vergrößerung beim ersten Einpassen.
    start_zoom: f32,
    renderer: Option<Arc<Mutex<render::Renderer>>>,
    next_texture: u64,
    dialog: (mpsc::Sender<Chosen>, mpsc::Receiver<Chosen>),
    install_question: bool,
    logo: Option<egui::TextureHandle>,
    shot: Option<Shot>,
}

struct Shot {
    path: PathBuf,
    frame: u32,
    result: Arc<Mutex<Option<Result<(), String>>>>,
}

impl Studio {
    pub fn new(cc: &eframe::CreationContext, files: Vec<PathBuf>, options: StartOptions) -> Self {
        look::apply(&cc.egui_ctx);
        let (renderer, problem) = match cc.gl.as_ref().map(|gl| render::Renderer::new(gl)) {
            Some(Ok(r)) => (Some(Arc::new(Mutex::new(r))), None),
            Some(Err(e)) => (None, Some(e)),
            None => (None, Some("kein OpenGL".into())),
        };
        let mut app = Self {
            docs: Vec::new(),
            play: None,
            time: 0.0,
            playing: true,
            looped: true,
            speed: 1.0,
            camera: {
                let start = render::Camera::default();
                render::Camera { yaw: options.camera.map_or(start.yaw, |c| c.0.to_radians()), ..start }
            },
            mode: Mode::Orbit,
            show: Toggles {
                texture: true,
                solid: true,
                wire: options.skeleton,
                bones: options.skeleton,
                names: options.skeleton,
                floor: true,
            },
            view: options.view.unwrap_or(View::Scene),
            list: if options.skeleton { List::Bones } else { List::Animations },
            mesh: None,
            bone: None,
            texture: (0, 0),
            texture_zoom: 0.0,
            texture_shift: egui::Vec2::ZERO,
            show_uv: true,
            show_alpha: false,
            data: Default::default(),
            hint: String::new(),
            message: (String::new(), false),
            fit_next: true,
            start_zoom: options.camera.map_or(1.0, |c| c.1),
            renderer,
            next_texture: 1,
            dialog: mpsc::channel(),
            install_question: false,
            logo: frame::logo(&cc.egui_ctx),
            shot: options.screenshot.map(|path| Shot { path, frame: 0, result: Default::default() }),
        };
        if files.is_empty() {
            app.load_demo(&cc.egui_ctx);
        } else {
            app.open(&cc.egui_ctx, files, false);
        }
        if let Some(e) = problem {
            app.message = (format!("Die 3D-Ansicht ist nicht verfügbar: {e}"), true);
        }
        app
    }

    // ---- Dateien ---------------------------------------------------------------

    fn load_demo(&mut self, ctx: &egui::Context) {
        let bytes = demo::bytes();
        self.clear();
        let made = GrFile::parse(&bytes).and_then(|f| Scene::from_file(&f).map(|s| (f, s)));
        match made {
            Ok((file, scene)) => self.add(ctx, "Beispielfigur".into(), None, bytes.len(), file, scene),
            Err(e) => self.message = (e, true),
        }
        self.message = ("Beispielfigur geladen. Öffne eigene GR2-Dateien oder ziehe sie ins Fenster.".into(), false);
    }

    fn clear(&mut self) {
        self.docs.clear();
        (self.play, self.mesh, self.bone, self.texture) = (None, None, None, (0, 0));
        self.data.reset(0);
        self.fit_next = true;
        self.time = 0.0;
    }

    fn open(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>, keep: bool) {
        let mut errors = Vec::new();
        let mut loaded = Vec::new();
        let mut missing = Vec::new();
        for path in paths {
            let title = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let made = std::panic::catch_unwind(|| open_with_pictures(&path))
                .unwrap_or_else(|_| Err("Die Datei ist vermutlich beschädigt.".into()));
            match made {
                Ok((file, scene, lost)) => {
                    missing.extend(lost);
                    let size = std::fs::metadata(&path).map_or(0, |m| m.len() as usize);
                    loaded.push((title, path, size, file, scene));
                }
                Err(e) => errors.push(format!("{title}: {e}")),
            }
        }
        // Animationsdateien ergänzen das Modell, statt es zu ersetzen.
        let has_model = loaded.iter().any(|l| !l.4.meshes.is_empty() || !l.4.skeletons.is_empty());
        if !keep && !loaded.is_empty() && (has_model || self.docs.iter().all(|d| d.path.is_none())) {
            self.clear();
        }
        let count = loaded.len();
        for (title, path, size, file, scene) in loaded {
            self.add(ctx, title, Some(path), size, file, scene);
        }
        if count > 0 {
            let d = self.docs.last().unwrap();
            self.message = (
                format!(
                    "{}: {}, {} Knochen, {}, {}",
                    if count == 1 { d.title.clone() } else { format!("{count} Dateien geladen, zuletzt {}", d.title) },
                    look::count(d.scene.meshes.len(), "Netz", "Netze"),
                    d.scene.skeletons.iter().map(|k| k.bones.len()).sum::<usize>(),
                    look::count(d.scene.animations.len(), "Animation", "Animationen"),
                    look::count(d.scene.textures.len(), "Textur", "Texturen")
                ),
                false,
            );
            if !missing.is_empty() {
                let text = missing_text(&missing);
                self.message.0 += &format!(" – {text} Mit „Texturen suchen …“ den Ordner mit den Bildern wählen.");
            }
        }
        if !errors.is_empty() {
            self.message = (errors.join("   |   "), true);
        }
    }

    fn add(&mut self, ctx: &egui::Context, title: String, path: Option<PathBuf>, size: usize, file: GrFile, scene: Scene) {
        let first_texture = self.next_texture;
        let mut pictures = Vec::new();
        for (i, t) in scene.textures.iter().enumerate() {
            self.next_texture += 1;
            if t.rgba.is_empty() {
                pictures.push(None);
                continue;
            }
            let image = egui::ColorImage::from_rgba_unmultiplied([t.width, t.height], &t.rgba);
            pictures.push(Some(ctx.load_texture(format!("{title}/{i}"), image, egui::TextureOptions::LINEAR)));
            if let Some(mut r) = self.renderer.as_ref().and_then(|r| r.lock().ok()) {
                r.uploads.push((first_texture + i as u64, t.width, t.height, t.rgba.clone()));
            }
        }
        let n = self.docs.len();
        if self.play.is_none_or(|p| self.docs[p.0].path.is_none()) || !scene.animations.is_empty() {
            if !scene.animations.is_empty() {
                self.play = Some((n, 0));
                self.time = 0.0;
            }
        }
        self.docs.push(Doc {
            models: scene.models_or_loose(),
            visible: vec![true; scene.meshes.len()],
            morphs: scene.meshes.iter().map(|m| vec![0.0; m.morphs.len()]).collect(),
            title,
            path,
            size,
            file,
            scene,
            pictures,
            first_texture,
        });
    }

    /// Ergänzt fehlende Texturen aus einem Ordner samt Unterordnern.
    fn add_pictures(&mut self, ctx: &egui::Context, folder: &Path) {
        let index = pictures::Index::new(folder);
        let (mut found, mut missing) = (0, Vec::new());
        for d in &mut self.docs {
            let before: Vec<bool> = d.scene.textures.iter().map(|t| !t.rgba.is_empty()).collect();
            missing.extend(pictures::attach(&mut d.scene, |name| index.find(name)));
            for (i, t) in d.scene.textures.iter().enumerate() {
                if before[i] || t.rgba.is_empty() {
                    continue;
                }
                found += 1;
                let image = egui::ColorImage::from_rgba_unmultiplied([t.width, t.height], &t.rgba);
                let name = format!("{}/{i}", d.title);
                d.pictures[i] = Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR));
                if let Some(mut r) = self.renderer.as_ref().and_then(|r| r.lock().ok()) {
                    r.uploads.push((d.first_texture + i as u64, t.width, t.height, t.rgba.clone()));
                }
            }
        }
        let mut text = format!("{} ergänzt.", look::count(found, "Textur", "Texturen"));
        if !missing.is_empty() {
            text += &format!(" {}", missing_text(&missing));
        }
        self.message = (text, found == 0);
    }

    fn save_blender(&mut self, path: PathBuf) {
        // Die mitgelieferte Beispielfigur nur speichern, wenn sonst nichts da ist.
        let own = self.docs.iter().any(|d| d.path.is_some());
        let scenes: Vec<&Scene> = self.docs.iter().filter(|d| d.path.is_some() || !own).map(|d| &d.scene).collect();
        self.message = match write_blender(&scenes, &path) {
            Ok(text) => (text, false),
            Err(e) => (format!("Speichern fehlgeschlagen: {e}"), true),
        };
    }

    fn ask(&self, ctx: &egui::Context, run: impl FnOnce() -> Option<Chosen> + Send + 'static) {
        let (sender, ctx) = (self.dialog.0.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(c) = run() {
                let _ = sender.send(c);
                ctx.request_repaint();
            }
        });
    }

    fn ask_open(&self, ctx: &egui::Context, keep: bool) {
        self.ask(ctx, move || {
            let files = rfd::FileDialog::new()
                .set_title("GR2-Dateien öffnen")
                .add_filter("GR2-Dateien", &["gr2", "GR2"])
                .add_filter("Alle Dateien", &["*"])
                .pick_files()?;
            Some(Chosen::Open(files, keep))
        });
    }

    fn save_doc(&self) -> Option<&Doc> {
        self.docs.iter().find(|d| !d.scene.meshes.is_empty()).or(self.docs.first())
    }

    fn handle_dialogs(&mut self, ctx: &egui::Context) {
        while let Ok(c) = self.dialog.1.try_recv() {
            let done = |r: std::io::Result<()>, good: String| match r {
                Ok(()) => (good, false),
                Err(e) => (format!("Speichern fehlgeschlagen: {e}"), true),
            };
            match c {
                Chosen::Open(files, keep) => self.open(ctx, files, keep),
                Chosen::SaveGr2(p) => {
                    let Some(d) = self.save_doc() else { continue };
                    if d.path.as_deref().is_some_and(|q| same_file(q, &p)) {
                        self.message = ("Bitte wähle einen neuen Namen, damit das Original erhalten bleibt.".into(), true);
                        continue;
                    }
                    let bytes = writer::write(&d.scene);
                    let good = format!("Gespeichert: {} ({} MB)", p.display(), decimal(bytes.len() as f64 / 1e6, 1));
                    self.message = done(std::fs::write(&p, bytes), good);
                }
                Chosen::SaveBlender(p) => self.save_blender(p),
                Chosen::Pictures(p) => self.add_pictures(ctx, &p),
                Chosen::SavePlugin(p) => {
                    let good = format!("Plugin gespeichert: {}. In Blender: Bearbeiten > Einstellungen > Add-ons > Installieren.", p.display());
                    self.message = done(std::fs::write(&p, plugin::zip()), good);
                }
            }
        }
        let dropped: Vec<PathBuf> =
            ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_owned()).collect());
        if !dropped.is_empty() {
            self.open(ctx, dropped, false);
        }
    }

    // ---- Bewegung ----------------------------------------------------------------

    fn duration(&self) -> f32 {
        self.play.map_or(0.0, |(d, a)| self.docs[d].scene.animations[a].duration)
    }

    fn advance(&mut self, ctx: &egui::Context) {
        let length = self.duration();
        if self.playing && length > 0.0 {
            let dt = if self.shot.is_some() { 1.0 / 60.0 } else { ctx.input(|i| i.stable_dt).min(0.1) };
            self.time += dt * self.speed;
            if self.looped {
                self.time = self.time.rem_euclid(length);
            } else if self.time >= length {
                (self.time, self.playing) = (length, false);
            }
            ctx.request_repaint();
        }
    }

    fn start(&mut self, doc: usize, animation: usize) {
        if self.play == Some((doc, animation)) {
            self.playing = !self.playing;
            if self.playing && self.time >= self.duration() {
                self.time = 0.0;
            }
        } else {
            (self.play, self.time, self.playing) = (Some((doc, animation)), 0.0, true);
        }
    }

    /// Umrechnung einer Datei in das Koordinatensystem des Fensters.
    fn to_view(scene: &Scene) -> Mat4 {
        let (turn, size, origin) = pose::basis(scene, Vec3::X, Vec3::Y, Vec3::Z);
        Mat4::from_mat3(turn * size) * Mat4::from_translation(-origin)
    }

    /// Haltung eines Modells im Raum des Fensters.
    fn posed(&self, doc: &Doc, model: &Model) -> Vec<Mat4> {
        let Some(k) = model.skeleton.map(|k| &doc.scene.skeletons[k]) else { return Vec::new() };
        let playing = self.play.and_then(|(d, a)| {
            let source = &self.docs[d].scene;
            let animation = &source.animations[a];
            let group = source.group_for(animation, &doc.scene, model)?;
            Some((animation, &source.groups[group]))
        });
        let world = match playing {
            Some((a, g)) => {
                let clock =
                    Clock { time: self.time, duration: a.duration, time_step: a.time_step, looped: self.looped };
                pose::world_pose(k, Some(g), &clock)
            }
            None => pose::rest_pose(k),
        };
        let place = pose::placement(model.placement.matrix(), k, playing.map(|p| p.1));
        let place = Self::to_view(&doc.scene) * place;
        world.into_iter().map(|w| place * w).collect()
    }

    fn morph_values(&self, doc: usize, mesh: usize) -> Vec<f32> {
        let d = &self.docs[doc];
        let mut values = d.morphs[mesh].clone();
        let Some((p, a)) = self.play else { return values };
        let source = &self.docs[p].scene;
        let a = &source.animations[a];
        for (value, shape) in values.iter_mut().zip(&d.scene.meshes[mesh].morphs) {
            let mut tracks = a.groups.iter().flat_map(|&g| &source.groups[g].vectors);
            if let Some(t) = tracks.find(|t| t.name == shape.name && t.dimension == 1) {
                let mut v = [0.0];
                t.curve.sample(self.time, a.duration, a.time_step, self.looped, &mut v);
                *value = v[0];
            }
        }
        values
    }

    // ---- 3D-Ansicht ----------------------------------------------------------------

    fn build_frame(&mut self) -> (render::Frame, Vec<(Vec3, String, bool)>, (Vec3, Vec3)) {
        let mut f = render::Frame { solid: self.show.solid, wire: self.show.wire, ..Default::default() };
        let mut names = Vec::new();
        let mut bounds = (Vec3::MAX, Vec3::MIN);
        for (d, doc) in self.docs.iter().enumerate() {
            for (n, model) in doc.models.iter().enumerate() {
                let world = self.posed(doc, model);
                let skeleton = model.skeleton.map(|k| &doc.scene.skeletons[k]);
                for &m in &model.meshes {
                    if !doc.visible[m] {
                        continue;
                    }
                    let mesh = &doc.scene.meshes[m];
                    let (mut points, mut normals) = pose::skin(mesh, skeleton, &world, &self.morph_values(d, m));
                    if skeleton.is_none() {
                        let c = Self::to_view(&doc.scene);
                        points.iter_mut().for_each(|p| *p = c.transform_point3(*p));
                        normals.iter_mut().for_each(|p| *p = c.transform_vector3(*p).normalize_or_zero());
                    }
                    let base = (f.vertices.len() / 8) as u32;
                    f.vertices.reserve(points.len() * 8);
                    let uv = mesh.uvs.first();
                    for (i, p) in points.iter().enumerate() {
                        bounds = (bounds.0.min(*p), bounds.1.max(*p));
                        f.vertices.extend(p.to_array());
                        f.vertices.extend(normals.get(i).copied().unwrap_or(Vec3::ZERO).to_array());
                        f.vertices.extend(uv.map_or([0.0; 2], |u| u[i]));
                    }
                    let first = f.indices.len();
                    f.indices.extend(mesh.triangles.iter().flatten().map(|i| i + base));
                    let picked = self.mesh == Some((d, m));
                    for g in &mesh.groups {
                        let material = mesh.materials.get(g.material).copied().flatten();
                        let texture = material.and_then(|m| doc.scene.materials[m].texture);
                        f.batches.push(render::Batch {
                            texture: texture.filter(|_| self.show.texture).map(|t| doc.first_texture + t as u64),
                            first: first + g.first * 3,
                            count: g.count * 3,
                            tint: if picked { [0.94, 0.59, 0.18, 0.16] } else { [0.0; 4] },
                        });
                    }
                }
                let Some(k) = skeleton else { continue };
                let only = model.meshes.iter().all(|&m| !doc.visible[m]) || model.meshes.is_empty();
                if only {
                    for w in &world {
                        let p = w.w_axis.truncate();
                        bounds = (bounds.0.min(p), bounds.1.max(p));
                    }
                }
                if !self.show.bones || (k.bones.len() < 2 && !model.meshes.is_empty()) {
                    continue;
                }
                for (i, b) in k.bones.iter().enumerate() {
                    let p = world[i].w_axis.truncate();
                    let picked = self.bone == Some((d, n, i));
                    let color = if picked { [1.0, 0.62, 0.15, 1.0] } else { [0.35, 0.85, 1.0, 0.9] };
                    if let Some(parent) = b.parent {
                        let from = world[parent].w_axis.truncate();
                        bone_shape(&mut f.overlay, from, p, color);
                    }
                    if picked {
                        let size = self.camera.distance * 0.05;
                        for (axis, c) in [(w3(world[i].x_axis), 0), (w3(world[i].y_axis), 1), (w3(world[i].z_axis), 2)] {
                            let mut tone = [0.25, 0.25, 0.25, 1.0];
                            tone[c] = 1.0;
                            render::Frame::line(&mut f.overlay, p, p + axis.normalize_or_zero() * size, tone);
                        }
                    }
                    if self.show.names || picked {
                        names.push((p, b.name.clone(), picked));
                    }
                }
            }
        }
        (f, names, bounds)
    }

    fn scene_view(&mut self, ui: &mut Ui) {
        let height = (ui.available_height() - 48.0).max(60.0);
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click_and_drag());
        look::gradient(ui.painter(), rect, look::VIEW);
        self.navigate(ui, &response, rect);
        if response.hovered() {
            self.hint = "Links ziehen: gewählte Betriebsart. Mitte ziehen: verschieben. Mausrad: Zoom. W A S D drehen, R und F zoomen.".into();
        }
        let (mut frame, names, bounds) = self.build_frame();
        if self.fit_next && bounds.0.x <= bounds.1.x {
            self.camera.fit(bounds.0, bounds.1);
            self.camera.zoom(std::mem::replace(&mut self.start_zoom, 1.0).ln());
            self.fit_next = false;
        }
        if self.show.floor {
            render::grid(&mut frame, &self.camera);
        }
        frame.matrix = self.camera.matrix(rect.width() / rect.height());
        frame.eye = self.camera.eye();
        let matrix = frame.matrix;
        let empty = frame.indices.is_empty() && frame.overlay.is_empty();
        if let Some(r) = self.renderer.clone() {
            let callback = egui_glow::CallbackFn::new(move |_, painter| {
                if let Ok(mut r) = r.lock() {
                    r.paint(painter.gl(), &frame);
                }
            });
            ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(callback) });
        }
        let painter = ui.painter_at(rect);
        let shadow = Color32::from_black_alpha(170);
        for (p, name, picked) in names.iter().take(400) {
            if let Some((x, y)) = render::project(matrix, *p) {
                let at = rect.min + vec2(x * rect.width(), y * rect.height()) + vec2(6.0, -6.0);
                let font = FontId::proportional(if *picked { 13.5 } else { 11.0 });
                painter.text(at + vec2(1.0, 1.0), Align2::LEFT_BOTTOM, name, font.clone(), shadow);
                painter.text(at, Align2::LEFT_BOTTOM, name, font, if *picked { look::PICK } else { look::TEXT });
            }
        }
        if empty {
            let text = if self.docs.iter().any(|d| !d.scene.animations.is_empty()) {
                "Diese Datei enthält nur Bewegungen.\nÖffne zusätzlich die Datei mit der passenden Figur über „Dazu laden“."
            } else {
                "Hier ist nichts zu sehen. Prüfe unten unter „Netze“, ob alles ausgeblendet ist."
            };
            painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(15.0), look::TEXT);
        }
        if let Some((d, a)) = self.play {
            let label = short_name(&self.docs[d].scene.animations[a].name);
            let text = painter.layout_no_wrap(label.to_owned(), FontId::proportional(13.0), look::TEXT);
            let pill = egui::Rect::from_min_size(rect.min + vec2(12.0, 12.0), text.size() + vec2(20.0, 10.0));
            painter.rect_filled(pill, 6, Color32::from_black_alpha(110));
            painter.galley(pill.min + vec2(10.0, 5.0), text, look::TEXT);
        }
        self.timeline(ui);
    }

    fn navigate(&mut self, ui: &Ui, response: &egui::Response, rect: egui::Rect) {
        let (delta, alt, middle, left) = ui.input(|i| {
            let p = &i.pointer;
            (p.delta(), i.modifiers.alt, p.button_down(PointerButton::Middle), p.button_down(PointerButton::Primary))
        });
        if response.dragged() {
            // Wie im Original: Alt mit Maustasten wählt die Bewegung direkt.
            let mode = match (alt, left, middle) {
                (true, true, true) => Mode::Zoom,
                (true, true, false) => Mode::Orbit,
                (_, _, true) => Mode::Pan,
                _ => self.mode,
            };
            match mode {
                Mode::Orbit => self.camera.orbit(delta.x, delta.y),
                Mode::Pan => self.camera.pan(delta.x, delta.y, rect.height()),
                Mode::Zoom => self.camera.zoom((delta.x - delta.y) * 0.006),
            }
            ui.ctx().request_repaint();
        }
        if response.hovered() {
            let wheel = ui.input(|i| i.smooth_scroll_delta().y);
            self.camera.zoom(wheel * 0.0022);
        }
        if ui.ctx().memory(|m| m.focused().is_some()) {
            return;
        }
        let held = |k| ui.input(|i| i.key_down(k)) as i32 as f32;
        let dt = ui.input(|i| i.stable_dt).min(0.05) * 220.0;
        let turn = vec2(held(Key::A) - held(Key::D), held(Key::W) - held(Key::S)) * dt;
        let zoom = (held(Key::R) - held(Key::F)) * dt * 0.008;
        if turn != egui::Vec2::ZERO || zoom != 0.0 {
            self.camera.orbit(turn.x, turn.y);
            self.camera.zoom(zoom);
            ui.ctx().request_repaint();
        }
        if ui.input(|i| i.key_pressed(Key::Space)) && self.play.is_some() {
            self.playing = !self.playing;
        }
        if ui.input(|i| i.key_pressed(Key::Home)) {
            self.fit_next = true;
        }
    }

    fn timeline(&mut self, ui: &mut Ui) {
        let length = self.duration();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.add_enabled_ui(length > 0.0, |ui| {
                let name = if self.playing { "Anhalten" } else { "Abspielen" };
                let b = ui.add_sized([32.0, 32.0], egui::Button::new("").corner_radius(16).fill(look::ACCENT));
                look::play_icon(ui, b.rect.center(), 6.5, self.playing, Color32::WHITE);
                b.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
                if b.clicked() {
                    self.playing = !self.playing;
                    if self.playing && self.time >= length {
                        self.time = 0.0;
                    }
                }
                self.note(&b, "Animation abspielen oder anhalten (Leertaste).");
                let room = (ui.available_width() - 352.0).max(60.0);
                ui.spacing_mut().slider_width = room;
                let slider = egui::Slider::new(&mut self.time, 0.0..=length.max(1e-3)).show_value(false).trailing_fill(true);
                let r = ui.add(slider);
                if r.dragged() || r.clicked() {
                    self.playing = false;
                }
                self.note(&r, "Zeitpunkt der Animation: ziehen, um Bild für Bild zu schauen.");
                ui.label(format!("{} / {} s", decimal(self.time as f64, 2), decimal(length as f64, 2)));
                ui.separator();
                ui.label(RichText::new("Tempo").color(look::DIM));
                let speed = egui::DragValue::new(&mut self.speed)
                    .speed(0.01)
                    .range(0.05..=4.0)
                    .custom_formatter(|v, _| format!("{} ×", decimal(v, 2)))
                    .custom_parser(|s| s.trim_end_matches(['×', ' ']).replace(',', ".").parse().ok());
                let r = ui.add(speed);
                self.note(&r, "Abspieltempo: ziehen oder anklicken und Zahl eingeben.");
                let r = ui.checkbox(&mut self.looped, "Schleife");
                self.note(&r, "Am Ende nahtlos wieder von vorn beginnen.");
            });
        });
    }

    fn note(&mut self, r: &egui::Response, text: &str) {
        if r.hovered() {
            self.hint = text.into();
        }
    }

    // ---- Texturen -------------------------------------------------------------------

    fn texture_view(&mut self, ui: &mut Ui) {
        let (d, t) = self.texture;
        let Some(texture) = self.docs.get(d).and_then(|x| x.scene.textures.get(t)).cloned() else {
            ui.centered_and_justified(|ui| ui.label("Diese Datei enthält keine Texturen."));
            return;
        };
        ui.add_space(5.0);
        ui.spacing_mut().interact_size.y = 27.0;
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.strong(file_name(&texture.name));
            ui.label(
                RichText::new(format!("{} × {}   {}", texture.width, texture.height, texture.encoding)).color(look::DIM),
            );
            ui.separator();
            let r = ui.checkbox(&mut self.show_uv, "Netz-Abwicklung");
            self.note(&r, "Zeigt, welche Stelle des Bildes auf welchem Dreieck liegt.");
            let r = ui.checkbox(&mut self.show_alpha, "Nur Alphakanal");
            self.note(&r, "Zeigt die Durchsichtigkeit als Graustufen.");
            if ui.button("Einpassen").clicked() {
                (self.texture_zoom, self.texture_shift) = (0.0, egui::Vec2::ZERO);
            }
        });
        ui.add_space(3.0);
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        look::gradient(&painter, rect, look::VIEW);
        let picture = self.docs[d].pictures[t].clone();
        let Some(picture) = picture else {
            let text = format!("{}\n{}", file_name(&texture.name), texture.note);
            painter.text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(15.0), look::WARN);
            return;
        };
        self.note(&response, "Ziehen verschiebt das Bild, das Mausrad vergrößert.");
        if response.dragged() {
            self.texture_shift += response.drag_delta();
        }
        if response.hovered() {
            self.texture_zoom += ui.input(|i| i.smooth_scroll_delta().y) * 0.004;
            self.texture_zoom = self.texture_zoom.clamp(-3.0, 5.0);
        }
        let size = vec2(texture.width as f32, texture.height as f32);
        let fit = ((rect.width() - 24.0) / size.x).min((rect.height() - 24.0) / size.y);
        let area = egui::Rect::from_center_size(rect.center() + self.texture_shift, size * fit * self.texture_zoom.exp());
        let whole = egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        // Schachbrett macht durchsichtige Stellen sichtbar.
        let tile = 12.0;
        let seen = area.intersect(rect);
        let mut y = seen.top();
        let mut row = 0;
        while y < seen.bottom() {
            let mut x = seen.left() + if row % 2 == 0 { 0.0 } else { tile };
            while x < seen.right() {
                let r = egui::Rect::from_min_size(pos2(x, y), vec2(tile, tile)).intersect(seen);
                painter.rect_filled(r, 0, Color32::from_gray(0x68));
                x += tile * 2.0;
            }
            y += tile;
            row += 1;
        }
        let shown = if self.show_alpha {
            let key = egui::Id::unique(("alpha", d, t, self.docs[d].first_texture));
            let cached: Option<egui::TextureHandle> = ui.data(|m| m.get_temp(key));
            cached.unwrap_or_else(|| {
                let gray: Vec<u8> = texture.rgba.chunks_exact(4).map(|p| p[3]).collect();
                let image = egui::ColorImage::from_gray([texture.width, texture.height], &gray);
                let h = ui.ctx().load_texture("alpha", image, egui::TextureOptions::LINEAR);
                ui.data_mut(|m| m.insert_temp(key, h.clone()));
                h
            })
        } else {
            picture
        };
        painter.image(shown.id(), area, whole, Color32::WHITE);
        painter.rect_stroke(area, 0, Stroke::new(1.0, look::EDGE), egui::StrokeKind::Outside);
        if self.show_uv {
            let lines = self.unwrap_lines(d, t);
            let stroke = Stroke::new(0.8, Color32::from_rgba_unmultiplied(255, 190, 90, 120));
            for [a, b] in lines {
                let to = |p: [f32; 2]| area.min + vec2(p[0] * area.width(), p[1] * area.height());
                painter.line_segment([to(a), to(b)], stroke);
            }
        }
    }

    /// Kanten aller Dreiecke, die diese Textur benutzen, in Texturkoordinaten.
    fn unwrap_lines(&self, d: usize, t: usize) -> Vec<[[f32; 2]; 2]> {
        let s = &self.docs[d].scene;
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (n, m) in s.meshes.iter().enumerate() {
            if self.mesh.is_some_and(|x| x.0 == d && x.1 != n && uses_texture(s, x.1, t)) {
                continue; // Ein ausgewähltes Netz wird allein gezeigt.
            }
            let Some(uv) = m.uvs.first() else { continue };
            for g in &m.groups {
                let material = m.materials.get(g.material).copied().flatten();
                if material.and_then(|m| s.materials[m].texture) != Some(t) {
                    continue;
                }
                for tri in &m.triangles[g.first..g.first + g.count] {
                    for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                        if out.len() < 60_000 && seen.insert((n, a.min(b), a.max(b))) {
                            out.push([uv[a as usize], uv[b as usize]]);
                        }
                    }
                }
            }
        }
        out
    }

    // ---- Listen unten ------------------------------------------------------------------

    fn lists(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let count = |f: fn(&Doc) -> usize| self.docs.iter().map(f).sum::<usize>();
            let tabs = [
                (List::Animations, "Animationen", Some(count(|d| d.scene.animations.len()))),
                (List::Meshes, "Netze", Some(count(|d| d.scene.meshes.len()))),
                (List::Bones, "Skelett", Some(count(|d| d.scene.skeletons.iter().map(|k| k.bones.len()).sum()))),
                (List::Textures, "Texturen", Some(count(|d| d.scene.textures.len()))),
                (List::Overview, "Datei", None),
            ];
            for (which, text, n) in tabs {
                if look::tab(ui, text, n, self.list == which).clicked() {
                    self.list = which;
                }
            }
        });
        egui::ScrollArea::vertical().id_salt(self.list as u8).auto_shrink(false).show(ui, |ui| {
            ui.add_space(4.0);
            match self.list {
                List::Animations => self.animation_list(ui),
                List::Meshes => self.mesh_list(ui),
                List::Bones => self.bone_list(ui),
                List::Textures => self.texture_list(ui),
                List::Overview => self.overview(ui),
            }
        });
    }

    fn animation_list(&mut self, ui: &mut Ui) {
        let mut clicked = None;
        table(ui, &["Status", "Name", "Länge", "Bilder/s", "Spuren", "Bewegte Knochen", "Datei"], |t| {
            for (d, doc) in self.docs.iter().enumerate() {
                for (n, a) in doc.scene.animations.iter().enumerate() {
                    let active = self.play == Some((d, n));
                    let groups = || a.groups.iter().map(|&g| &doc.scene.groups[g]);
                    let moving = groups()
                        .flat_map(|g| &g.tracks)
                        .filter(|t| t.rotation.is_animated() || t.position.is_animated() || t.scale.is_animated());
                    let cells = [
                        if active && self.playing { "läuft" } else if active { "Pause" } else { "" }.to_owned(),
                        short_name(&a.name).to_owned(),
                        format!("{} s", decimal(a.duration as f64, 2)),
                        if a.time_step > 0.0 { decimal(1.0 / a.time_step as f64, 0) } else { "–".into() },
                        number(groups().map(|g| g.tracks.len() + g.vectors.len()).sum()),
                        number(moving.count()),
                        doc.title.clone(),
                    ];
                    if t.row(&cells, active) {
                        clicked = Some((d, n));
                    }
                }
            }
        });
        if let Some((d, n)) = clicked {
            self.start(d, n);
        }
        if ui.ui_contains_pointer() {
            self.hint = "Klicken spielt eine Animation ab, erneutes Klicken hält sie an.".into();
        }
    }

    fn mesh_list(&mut self, ui: &mut Ui) {
        let (mut flip, mut jump) = (None, None);
        table(ui, &["Sichtbar", "Name", "Dreiecke", "Punkte", "Knochen", "Texturlagen", "Formen", "Material"], |t| {
            for (d, doc) in self.docs.iter().enumerate() {
                for (n, m) in doc.scene.meshes.iter().enumerate() {
                    let names: Vec<_> =
                        m.materials.iter().flatten().map(|&i| doc.scene.materials[i].name.as_str()).collect();
                    let loose = !doc.models.iter().any(|x| x.meshes.contains(&n));
                    let cells = [
                        if loose { "–" } else if doc.visible[n] { "an" } else { "aus" }.to_owned(),
                        m.name.clone(),
                        number(m.triangles.len()),
                        number(m.positions.len()),
                        number(m.bone_names.len()),
                        number(m.uvs.len()),
                        number(m.morphs.len()),
                        names.join(", "),
                    ];
                    if t.row(&cells, self.mesh == Some((d, n))) {
                        if t.column == 0 { flip = Some((d, n)) } else { jump = Some((d, n)) }
                    }
                }
            }
        });
        if let Some((d, n)) = flip {
            self.docs[d].visible[n] = !self.docs[d].visible[n];
        }
        if let Some(p) = jump {
            self.mesh = if self.mesh == Some(p) { None } else { Some(p) };
            let file = &self.docs[p.0].file;
            self.data.jump(file, p.0, "Meshes", p.1);
        }
        if let Some((d, n)) = self.mesh {
            let names: Vec<String> = self.docs[d].scene.meshes[n].morphs.iter().map(|m| m.name.clone()).collect();
            if !names.is_empty() {
                look::heading(ui, "Formen des ausgewählten Netzes (ohne laufende Animation)");
                for (name, value) in names.iter().zip(&mut self.docs[d].morphs[n]) {
                    ui.add(egui::Slider::new(value, 0.0..=1.0).text(name));
                }
            }
        }
        if ui.ui_contains_pointer() {
            self.hint = "Klick auf „an“ blendet ein Netz aus, Klick auf den Namen hebt es hervor. „–“ gehört zu keinem Modell.".into();
        }
    }

    fn bone_list(&mut self, ui: &mut Ui) {
        let mut clicked = None;
        table(ui, &["Nr.", "Knochen", "Hängt an", "Kinder", "Punkte im Netz", "Modell"], |t| {
            for (d, doc) in self.docs.iter().enumerate() {
                for (m, model) in doc.models.iter().enumerate() {
                    let Some(k) = model.skeleton.map(|k| &doc.scene.skeletons[k]) else { continue };
                    let mut touched: HashMap<&str, usize> = HashMap::new();
                    for &i in &model.meshes {
                        let mesh = &doc.scene.meshes[i];
                        if mesh.is_rigid() {
                            if let Some(b) = mesh.bone_names.first() {
                                *touched.entry(b).or_default() += mesh.positions.len();
                            }
                        }
                        for (w, j) in mesh.weights.iter().zip(&mesh.joints) {
                            for (_, j) in w.iter().zip(j).filter(|(w, _)| **w > 0.0) {
                                if let Some(b) = mesh.bone_names.get(*j as usize) {
                                    *touched.entry(b).or_default() += 1;
                                }
                            }
                        }
                    }
                    for (i, b) in k.bones.iter().enumerate() {
                        let mut depth = 0;
                        let mut up = b.parent;
                        while let (Some(p), true) = (up, depth < 40) {
                            depth += 1;
                            up = k.bones[p].parent;
                        }
                        let cells = [
                            i.to_string(),
                            format!("{}{}", "   ".repeat(depth.min(14)), b.name),
                            b.parent.map_or("–".into(), |p| k.bones[p].name.clone()),
                            number(k.bones.iter().filter(|c| c.parent == Some(i)).count()),
                            number(touched.get(b.name.as_str()).copied().unwrap_or(0)),
                            model.name.clone(),
                        ];
                        if t.row(&cells, self.bone == Some((d, m, i))) {
                            clicked = Some((d, m, i));
                        }
                    }
                }
            }
        });
        if let Some(b) = clicked {
            self.bone = if self.bone == Some(b) { None } else { Some(b) };
            self.show.bones |= self.bone.is_some();
        }
        if ui.ui_contains_pointer() {
            self.hint = "Klicken hebt den Knochen in der 3D-Ansicht hervor.".into();
        }
    }

    fn texture_list(&mut self, ui: &mut Ui) {
        let mut clicked = None;
        table(ui, &["Name", "Größe", "Speicherform", "Lesbar", "Datei"], |t| {
            for (d, doc) in self.docs.iter().enumerate() {
                for (n, x) in doc.scene.textures.iter().enumerate() {
                    let cells = [
                        file_name(&x.name).to_owned(),
                        format!("{} × {}", x.width, x.height),
                        x.encoding.to_owned(),
                        if x.rgba.is_empty() { x.note.clone() } else { "ja".into() },
                        doc.title.clone(),
                    ];
                    if t.row(&cells, self.view == View::Textures && self.texture == (d, n)) {
                        clicked = Some((d, n));
                    }
                }
            }
        });
        if let Some(t) = clicked {
            (self.texture, self.view) = (t, View::Textures);
            (self.texture_zoom, self.texture_shift) = (0.0, egui::Vec2::ZERO);
        }
        if ui.ui_contains_pointer() {
            self.hint = "Klicken öffnet die Textur oben im Reiter „Texturen“.".into();
        }
    }

    fn overview(&mut self, ui: &mut Ui) {
        let mut open = None;
        for (d, doc) in self.docs.iter().enumerate() {
            let (f, s) = (&doc.file, &doc.scene);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space(14.0);
                ui.strong(&doc.title);
                if ui.small_button("Im Detail ansehen").clicked() {
                    open = Some(d);
                }
            });
            let check = if f.crc_ok { "in Ordnung" } else { "stimmt nicht – die Datei ist wohl beschädigt" };
            let axes = s.axes.as_ref().map_or("nicht angegeben".to_owned(), |a| {
                let up = if a.up.y.abs() > 0.5 { "Y" } else if a.up.z.abs() > 0.5 { "Z" } else { "X" };
                format!("{up} zeigt nach oben, {} Einheiten je Meter", decimal(a.units_per_meter as f64, 0))
            });
            let packed: usize = f.sections.iter().map(|x| x.packed_size).sum();
            let full: usize = f.sections.iter().map(|x| x.data.len()).sum();
            let mut methods: Vec<&str> =
                f.sections.iter().filter(|x| !x.data.is_empty()).map(|x| x.compression_name()).collect();
            methods.sort();
            methods.dedup();
            let rows = [
                ("Größe", format!("{} KB", number(doc.size / 1024))),
                ("Format", format!(
                    "Version {}, {} Bit, {}", f.version, if f.wide { 64 } else { 32 },
                    if f.big_endian { "Big Endian" } else { "Little Endian" }
                )),
                ("Prüfsumme", check.to_owned()),
                ("Packverfahren", format!("{} (gepackt {} KB, entpackt {} KB)", methods.join(", "), number(packed / 1024), number(full / 1024))),
                ("Erstellt mit", if s.tool.is_empty() { "unbekannt".into() } else { s.tool.clone() }),
                ("Quelle", if s.source.is_empty() { "–".into() } else { file_name(&s.source).to_owned() }),
                ("Achsen", axes),
                ("Inhalt", format!(
                    "{}, {}, {}, {}",
                    look::count(s.models.len(), "Modell", "Modelle"),
                    look::count(s.meshes.len(), "Netz", "Netze"),
                    look::count(s.meshes.iter().map(|m| m.triangles.len()).sum(), "Dreieck", "Dreiecke"),
                    look::count(s.materials.len(), "Material", "Materialien")
                )),
            ];
            egui::Grid::new(("datei", d)).num_columns(2).spacing([18.0, 3.0]).show(ui, |ui| {
                for (k, v) in rows {
                    ui.horizontal(|ui| {
                        ui.add_space(14.0);
                        ui.label(RichText::new(k).color(look::DIM));
                    });
                    ui.label(v);
                    ui.end_row();
                }
            });
            ui.add_space(8.0);
        }
        if let Some(d) = open {
            self.data.reset(d);
            self.view = View::Data;
        }
    }

    // ---- Leiste rechts ------------------------------------------------------------------

    fn sidebar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            look::heading(ui, "Dateien");
            let r = look::primary(ui, look::Icon::Open, "Öffnen …");
            self.note(&r, "GR2-Dateien öffnen. Reine Bewegungsdateien ergänzen das geladene Modell.");
            if r.clicked() {
                self.ask_open(&ctx, false);
            }
            let r = look::action(ui, look::Icon::Add, "Dazu laden …", !self.docs.is_empty());
            self.note(&r, "Weitere Figuren oder Bewegungen hinzufügen, ohne die geladenen zu schließen.");
            if r.clicked() {
                self.ask_open(&ctx, true);
            }
            let r = look::action(ui, look::Icon::Save, "Als GR2 speichern …", !self.docs.is_empty());
            self.note(&r, "Schreibt das Modell als neue, ungepackte GR2-Datei der Version 7. Das Original bleibt erhalten.");
            if r.clicked() {
                let name = self.save_doc().map_or(String::new(), |d| d.title.trim_end_matches(".gr2").to_owned());
                self.ask(&ctx, move || {
                    let d = rfd::FileDialog::new().add_filter("GR2-Datei", &["gr2"]);
                    d.set_file_name(format!("{name}_neu.gr2")).save_file().map(Chosen::SaveGr2)
                });
            }
            let r = look::action(ui, look::Icon::Picture, "Texturen suchen …", !self.docs.is_empty());
            self.note(&r, "Ordner mit Bildern wählen (DDS, TGA, PNG, JPG, BMP), falls Texturen fehlen. Unterordner zählen mit.");
            if r.clicked() {
                self.ask(&ctx, || {
                    let d = rfd::FileDialog::new().set_title("Ordner mit Texturen wählen");
                    d.pick_folder().map(Chosen::Pictures)
                });
            }
            let r = look::action(ui, look::Icon::Figure, "Beispielfigur", true);
            self.note(&r, "Lädt die mitgelieferte Beispielfigur mit drei Bewegungen.");
            if r.clicked() {
                self.load_demo(&ctx);
            }

            look::divider(ui);
            look::heading(ui, "Blender");
            let r = look::action(ui, look::Icon::Export, "Für Blender speichern …", !self.docs.is_empty());
            self.note(&r, "Figur, Skelett, alle geladenen Animationen und Texturen in eine GLB-Datei. Blender öffnet sie ohne Plugin.");
            if r.clicked() {
                let name = self.save_doc().map_or(String::new(), |d| d.title.trim_end_matches(".gr2").to_owned());
                self.ask(&ctx, move || {
                    let d = rfd::FileDialog::new().add_filter("GLB für Blender", &["glb"]);
                    d.set_file_name(format!("{name}.glb")).save_file().map(Chosen::SaveBlender)
                });
            }
            let r = look::action(ui, look::Icon::Plugin, "Plugin einrichten …", true);
            self.note(&r, "Legt das Import/Export-Plugin in die gefundenen Blender-Versionen.");
            if r.clicked() {
                self.install_question = true;
            }
            let r = look::action(ui, look::Icon::Package, "Plugin als ZIP …", true);
            self.note(&r, "Speichert das Plugin als ZIP, z. B. für einen anderen Rechner (Windows oder Linux).");
            if r.clicked() {
                self.ask(&ctx, || {
                    let d = rfd::FileDialog::new().add_filter("ZIP-Datei", &["zip"]);
                    d.set_file_name("gr2_studio.zip").save_file().map(Chosen::SavePlugin)
                });
            }

            look::divider(ui);
            look::heading(ui, "Kamera – links ziehen");
            let modes = [
                (Mode::Orbit, "Drehen", "Ziehen dreht die Kamera um das Modell."),
                (Mode::Pan, "Verschieben", "Ziehen verschiebt den Bildausschnitt."),
                (Mode::Zoom, "Zoomen", "Ziehen holt das Modell näher heran oder weiter weg."),
            ];
            let size = vec2(ui.available_width(), 30.0);
            let fields = look::segments(ui, size, &modes.map(|(mode, name, _)| (name, self.mode == mode)));
            for (r, (mode, _, text)) in fields.iter().zip(modes) {
                self.note(r, text);
                if r.clicked() {
                    self.mode = mode;
                }
            }
            ui.add_space(2.0);
            let r = look::action(ui, look::Icon::Fit, "Alles einpassen", true);
            self.note(&r, "Rückt das ganze Modell ins Bild (Taste Pos1).");
            if r.clicked() {
                self.fit_next = true;
            }

            look::divider(ui);
            look::heading(ui, "Anzeige");
            let mut hints = Vec::new();
            {
                let s = &mut self.show;
                hints.push((look::toggle(ui, "Flächen", &mut s.solid), "Oberflächen des Modells zeigen."));
                hints.push((look::toggle(ui, "Texturen", &mut s.texture), "Bilder auf den Oberflächen zeigen."));
                hints.push((look::toggle(ui, "Drahtgitter", &mut s.wire), "Kanten aller Dreiecke zeigen."));
                hints.push((look::toggle(ui, "Skelett", &mut s.bones), "Knochen durch das Modell hindurch zeigen."));
                hints.push((look::toggle(ui, "Knochennamen", &mut s.names), "Namen an die Knochen schreiben."));
                hints.push((look::toggle(ui, "Boden", &mut s.floor), "Gitter auf Bodenhöhe zeigen."));
            }
            if hints[4].0.clicked() && self.show.names {
                self.show.bones = true;
            }
            for (r, text) in hints {
                self.note(&r, text);
            }

            if cfg!(target_os = "linux") {
                look::divider(ui);
                ui.add_space(4.0);
                let r = look::action(ui, look::Icon::Menu, "Ins Startmenü", true);
                self.note(&r, "Legt einen Eintrag mit Symbol im Startmenü an. Die Programmdatei bleibt, wo sie ist.");
                if r.clicked() {
                    self.message = match menu::install() {
                        Ok(()) => ("Eingetragen: Suche im Startmenü nach „GR2 Studio“.".into(), false),
                        Err(e) => (format!("Der Startmenü-Eintrag ließ sich nicht anlegen: {e}"), true),
                    };
                }
            }
        });
    }

    fn install_window(&mut self, ctx: &egui::Context) {
        if !self.install_question {
            return;
        }
        let folders = plugin::blender_folders();
        let mut close = false;
        egui::Window::new("Blender-Plugin einrichten")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(430.0);
                if folders.is_empty() {
                    ui.label("Auf diesem Rechner wurde kein Blender ab Version 3.6 gefunden. Starte Blender einmal oder speichere das Plugin als ZIP und installiere es dort von Hand.");
                } else {
                    ui.label("Das Plugin wird in diese Ordner kopiert:");
                    for f in &folders {
                        ui.label(RichText::new(f.join("scripts").join("addons").display().to_string()).color(look::DIM));
                    }
                    ui.add_space(4.0);
                    ui.label("Danach in Blender: Bearbeiten > Einstellungen > Add-ons, „GR2 Studio“ suchen und das Häkchen setzen.");
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if !folders.is_empty() && ui.add(egui::Button::new("Einrichten").fill(look::ACCENT)).clicked() {
                        let failed: Vec<String> = folders
                            .iter()
                            .filter_map(|f| plugin::install(f).err().map(|e| format!("{}: {e}", f.display())))
                            .collect();
                        self.message = if failed.is_empty() {
                            ("Plugin eingerichtet. Starte Blender neu und schalte es unter Add-ons ein.".into(), false)
                        } else {
                            (format!("Einrichten fehlgeschlagen – {}", failed.join("; ")), true)
                        };
                        close = true;
                    }
                    if ui.button(if folders.is_empty() { "Schließen" } else { "Abbrechen" }).clicked() {
                        close = true;
                    }
                });
            });
        self.install_question = !close;
    }

    fn status(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.add_space(12.0);
            let mode = match self.mode {
                Mode::Orbit => "Drehen",
                Mode::Pan => "Verschieben",
                Mode::Zoom => "Zoomen",
            };
            ui.label(RichText::new("Modus").color(look::DIM));
            ui.label(RichText::new(mode));
            ui.separator();
            let (text, color) = if !self.hint.is_empty() {
                (self.hint.clone(), look::DIM)
            } else {
                (self.message.0.clone(), if self.message.1 { look::WARN } else { look::TEXT })
            };
            ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
        });
    }

    // ---- Bildschirmfoto ------------------------------------------------------------------

    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        shot.frame += 1;
        if shot.frame == 120 {
            let (path, result) = (shot.path.clone(), shot.result.clone());
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
                *result.lock().unwrap() = Some(save_png(&path, &image));
            })));
        }
        let done = shot.result.lock().unwrap().take();
        if done.is_some() || shot.frame > 1200 {
            match done.unwrap_or_else(|| Err("Das Fenster hat kein Bild geliefert.".into())) {
                Ok(()) => println!("Bild gespeichert: {}", shot.path.display()),
                Err(e) => {
                    eprintln!("Bild nicht gespeichert: {e}");
                    std::process::exit(1);
                }
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        // Weiterzeichnen, auch wenn das Fenster verdeckt oder nicht aktiv ist.
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        ctx.request_repaint();
    }
}

/// Öffnet eine Datei samt der Bilder, die daneben liegen. Liefert auch die
/// Namen der Bilder, die fehlen.
fn open_with_pictures(path: &Path) -> Result<(GrFile, Scene, Vec<String>), String> {
    let (file, mut scene) = Scene::open(path)?;
    let folder = path.canonicalize().ok().and_then(|p| p.parent().map(Path::to_owned)).unwrap_or_default();
    let missing = pictures::attach(&mut scene, |name| pictures::find(&folder, name));
    Ok((file, scene, missing))
}

fn missing_text(names: &[String]) -> String {
    let shown = names.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
    let more = if names.len() > 3 { format!(" und {} weitere", names.len() - 3) } else { String::new() };
    format!("Texturen ohne Bild: {shown}{more}.")
}

fn write_blender(scenes: &[&Scene], path: &Path) -> Result<String, String> {
    let (bytes, warnings) = gltf::write(scenes)?;
    std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
    let size = decimal(bytes.len() as f64 / 1e6, 1);
    let mut text = format!("Gespeichert: {} ({size} MB). In Blender: Datei > Importieren > glTF 2.0.", path.display());
    if !warnings.is_empty() {
        text += &format!(" Hinweis: {}.", warnings.join("; "));
    }
    Ok(text)
}

/// Ohne Fenster: GR2-Dateien zusammen als GLB speichern.
pub fn convert(files: &[PathBuf], target: &Path) -> Result<String, String> {
    let scenes: Result<Vec<Scene>, String> = files
        .iter()
        .map(|p| open_with_pictures(p).map(|x| x.1).map_err(|e| format!("{}: {e}", p.display())))
        .collect();
    write_blender(&scenes?.iter().collect::<Vec<_>>(), target)
}

fn w3(v: glam::Vec4) -> Vec3 {
    v.truncate()
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Animationsnamen sind oft ganze Pfade.
fn short_name(name: &str) -> &str {
    let n = file_name(name);
    n.strip_suffix(".mb").or(n.strip_suffix(".ma")).or(n.strip_suffix(".max")).unwrap_or(n)
}

fn uses_texture(s: &Scene, mesh: usize, texture: usize) -> bool {
    s.meshes[mesh].materials.iter().flatten().any(|&m| s.materials[m].texture == Some(texture))
}

/// Knochen als schmale Doppelpyramide.
fn bone_shape(list: &mut Vec<f32>, a: Vec3, b: Vec3, color: [f32; 4]) {
    let axis = b - a;
    let length = axis.length();
    if length < 1e-6 {
        return;
    }
    let side = axis.any_orthonormal_vector();
    let up = axis.normalize().cross(side);
    let waist = a + axis * 0.15;
    let r = length * 0.07;
    let ring = [waist + side * r, waist + up * r, waist - side * r, waist - up * r];
    for i in 0..4 {
        render::Frame::line(list, a, ring[i], color);
        render::Frame::line(list, ring[i], b, color);
        render::Frame::line(list, ring[i], ring[(i + 1) % 4], color);
    }
}

fn save_png(path: &Path, image: &egui::ColorImage) -> Result<(), String> {
    let text = |e: &dyn std::fmt::Display| e.to_string();
    if let Some(p) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(p).map_err(|e| text(&e))?;
    }
    let file = std::fs::File::create(path).map_err(|e| text(&e))?;
    let mut e = png::Encoder::new(std::io::BufWriter::new(file), image.resolution()[0] as u32, image.resolution()[1] as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    let rgb: Vec<u8> = image.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]).collect();
    let mut w = e.write_header().map_err(|e| text(&e))?;
    w.write_image_data(&rgb).map_err(|e| text(&e))
}

// ---- Tabelle -----------------------------------------------------------------------------

struct Table<'a> {
    ui: &'a mut Ui,
    row: usize,
    /// Spalte des letzten Klicks.
    column: usize,
}

fn table(ui: &mut Ui, head: &[&str], rows: impl FnOnce(&mut Table)) {
    let id = ui.scope_id().with(head[0]).with(head.len());
    let margin = egui::Frame::new().inner_margin(egui::Margin { left: 14, ..Default::default() });
    let grid = egui::Grid::new(id).num_columns(head.len()).spacing([24.0, 8.0]).min_col_width(28.0);
    margin.show(ui, |ui| grid.show(ui, |ui| {
        for h in head {
            ui.label(RichText::new(*h).size(11.5).color(look::DIM));
        }
        ui.end_row();
        let mut t = Table { ui, row: 0, column: 0 };
        rows(&mut t);
        if t.row == 0 {
            t.ui.label("");
            t.ui.label(RichText::new("Nichts vorhanden").color(look::DIM));
        }
    }));
}

impl Table<'_> {
    /// Zeichnet eine Zeile und meldet, ob sie angeklickt wurde.
    fn row(&mut self, cells: &[String], active: bool) -> bool {
        let ui = &mut *self.ui;
        let back = ui.painter().add(egui::Shape::Noop);
        let (left, right) = (ui.clip_rect().left(), ui.clip_rect().right());
        let mut line = egui::Rect::NOTHING;
        for c in cells {
            let mut text: String = c.chars().take(70).collect();
            if text.len() < c.len() {
                text.push('…');
            }
            let r = ui.add(egui::Label::new(text).extend());
            line = line.union(r.rect);
        }
        let area = egui::Rect::from_min_max(pos2(left, line.top() - 4.0), pos2(right, line.bottom() + 4.0));
        let response = ui.interact(area, ui.scope_id().with(("zeile", self.row)), Sense::click());
        let label = cells.iter().filter(|c| c.chars().count() > 1).cloned().collect::<Vec<_>>().join(", ");
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, true, active, &label));
        let fill = if response.hovered() {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else if active {
            look::ACCENT.gamma_multiply(0.28)
        } else if self.row % 2 == 0 {
            ui.visuals().faint_bg_color
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().set(back, egui::Shape::rect_filled(area, 0, fill));
        if active {
            ui.painter().rect_filled(area.with_max_x(left + 3.0), 0, look::ACCENT);
        }
        if response.clicked() {
            let first_end = left + 78.0;
            self.column = response.interact_pointer_pos().map_or(1, |p| (p.x > first_end) as usize);
        }
        self.row += 1;
        ui.end_row();
        response.clicked()
    }
}

impl eframe::App for Studio {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // Außerhalb der runden Ecken ist das Fenster durchsichtig.
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_dialogs(&ctx);
        self.advance(&ctx);
        self.hint.clear();
        let plain = |color| egui::Frame::new().fill(color);
        let round = frame::corner(&ctx);
        let top = plain(look::BAR).corner_radius(egui::CornerRadius { nw: round, ne: round, sw: 0, se: 0 });
        Panel::top("titel").exact_size(frame::HEIGHT).frame(top).show(ui, |ui| self.title_bar(ui));

        // Die Statuszeile zeigt Hinweise der Bereiche, daher zuletzt füllen.
        let status = Panel::bottom("status").exact_size(28.0).frame(plain(look::BAR).corner_radius(egui::CornerRadius { nw: 0, ne: 0, sw: round, se: round })).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.available_rect_before_wrap()
        });
        let side = egui::Frame::new().fill(look::BAR).inner_margin(egui::Margin { left: 12, right: 12, top: 2, bottom: 6 });
        Panel::right("leiste").exact_size(236.0).resizable(false).frame(side).show(ui, |ui| self.sidebar(ui));
        Panel::bottom("listen")
            .resizable(true)
            .default_size(214.0)
            .size_range(90.0..=600.0)
            .frame(plain(look::PANE))
            .show(ui, |ui| {
                let r = ui.max_rect();
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(r.width(), look::TAB_HEIGHT)), 0, look::BAR);
                self.lists(ui);
            });
        egui::CentralPanel::default().frame(plain(look::PANE)).show(ui, |ui| {
            match self.view {
                View::Scene => {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    self.scene_view(ui);
                }
                View::Textures => self.texture_view(ui),
                View::Data => {
                    if self.docs.len() > 1 {
                        ui.horizontal_wrapped(|ui| {
                            for (d, doc) in self.docs.iter().enumerate() {
                                if ui.selectable_label(self.data.doc == d, &doc.title).clicked() {
                                    self.data.reset(d);
                                }
                            }
                        });
                    }
                    if let Some(doc) = self.docs.get(self.data.doc) {
                        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                            self.data.show(ui, &doc.file);
                        });
                    }
                }
            }
        });
        let mut line = ui.new_child(egui::UiBuilder::new().max_rect(status.inner));
        self.status(&mut line);
        self.install_window(&ctx);
        frame::border(ui);
        self.take_shot(&ctx);
    }
}

#[derive(Default)]
pub struct StartOptions {
    pub screenshot: Option<PathBuf>,
    view: Option<View>,
    skeleton: bool,
    camera: Option<(f32, f32)>,
}

impl StartOptions {
    /// „Grad“ oder „Grad,Vergrößerung“, z. B. „180,1.4“. Liefert, ob der Text verständlich war.
    pub fn start_camera(&mut self, text: &str) -> bool {
        let (turn, zoom) = text.split_once(',').unwrap_or((text, "1"));
        self.camera = turn.parse().ok().zip(zoom.parse().ok()).filter(|c: &(f32, f32)| c.0.is_finite() && c.1.is_finite() && c.1 > 0.0);
        self.camera.is_some()
    }

    /// Startet direkt in einem anderen Reiter („texturen“, „daten“) oder mit Drahtgitter und Knochen („skelett“).
    pub fn start_view(&mut self, name: &str) {
        self.skeleton = name == "skelett";
        self.view = match name {
            "texturen" => Some(View::Textures),
            "daten" => Some(View::Data),
            _ => None,
        };
    }
}

pub fn run(files: Vec<PathBuf>, options: StartOptions) -> Result<(), String> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("GR2 Studio")
        .with_app_id("gr2-studio")
        .with_inner_size([1280.0, 820.0])
        .with_min_inner_size([820.0, 520.0])
        .with_decorations(!frame::OWN)
        .with_transparent(frame::ROUND)
        .with_drag_and_drop(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(menu::PNG) {
        viewport = viewport.with_icon(icon);
    }
    let picture = options.screenshot.is_some();
    if picture {
        // Fürs Foto nicht in den Vordergrund drängen.
        viewport = viewport.with_active(false);
        if cfg!(windows) {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
    }
    let mut native = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        depth_buffer: 24,
        multisampling: 4,
        ..Default::default()
    };
    // Ein verdecktes Fenster bekommt sonst nie die Freigabe fürs nächste Bild.
    native.glow_options.vsync = !picture;
    #[cfg(target_os = "macos")]
    if picture {
        native.event_loop_builder = Some(Box::new(|b| {
            use winit::platform::macos::EventLoopBuilderExtMacOS;
            b.with_activate_ignoring_other_apps(false);
        }));
    }
    eframe::run_native("GR2 Studio", native, Box::new(|cc| Ok(Box::new(Studio::new(cc, files, options)))))
        .map_err(|e| e.to_string())
}

pub fn demo_file() -> Vec<u8> {
    demo::bytes()
}

// Nur, damit die Zeichenschicht denselben OpenGL-Typ wie eframe benutzt.
const _: fn(&glow::Context) -> Result<render::Renderer, String> = render::Renderer::new;
