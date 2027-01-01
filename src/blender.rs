//! Brücke zu Blender: eine einzige C-Funktion nimmt eine Anfrage entgegen und
//! liefert eine Antwort. Beide bestehen aus JSON plus einem Block Rohdaten:
//! `u32 Länge | JSON | Füllbytes bis 8 | Rohdaten`.

use crate::gr2::curve::Curve;
use crate::gr2::pictures;
use crate::gr2::pose::{self, Clock};
use crate::gr2::scene::*;
use crate::gr2::texture::Texture;
use crate::gr2::writer;
use glam::{Mat3, Mat4, Quat, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;

// ---- Rohdatenblock -------------------------------------------------------------

#[derive(Default)]
struct Pack(Vec<u8>);

impl Pack {
    fn floats(&mut self, v: impl IntoIterator<Item = f32>) -> Value {
        let at = self.0.len();
        v.into_iter().for_each(|x| self.0.extend(x.to_le_bytes()));
        json!({"at": at, "n": (self.0.len() - at) / 4, "t": "f"})
    }

    fn ints(&mut self, v: impl IntoIterator<Item = u32>) -> Value {
        let at = self.0.len();
        v.into_iter().for_each(|x| self.0.extend(x.to_le_bytes()));
        json!({"at": at, "n": (self.0.len() - at) / 4, "t": "i"})
    }
}

fn frame(info: &Value, data: &[u8]) -> Vec<u8> {
    let mut text = info.to_string().into_bytes();
    text.resize((text.len() + 4).next_multiple_of(8) - 4, b' ');
    let mut out = (text.len() as u32).to_le_bytes().to_vec();
    out.extend(text);
    out.extend(data);
    out
}

#[derive(Deserialize, Default, Clone, Copy)]
struct Span {
    at: usize,
    n: usize,
}

impl Span {
    fn floats(self, data: &[u8]) -> Result<Vec<f32>, String> {
        Ok(self.words(data)?.into_iter().map(f32::from_bits).collect())
    }

    fn words(self, data: &[u8]) -> Result<Vec<u32>, String> {
        let end = self.n.checked_mul(4).and_then(|n| n.checked_add(self.at));
        let part = end.and_then(|e| data.get(self.at..e)).ok_or("Die Daten aus Blender sind unvollständig.")?;
        Ok(part.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect())
    }

    fn bytes(self, data: &[u8]) -> Result<&[u8], String> {
        let end = self.at.checked_add(self.n);
        Ok(end.and_then(|e| data.get(self.at..e)).ok_or("Die Daten aus Blender sind unvollständig.")?)
    }
}

// ---- Laden -----------------------------------------------------------------------

#[derive(Deserialize)]
struct Load {
    path: String,
    fps: f32,
    #[serde(default = "one")]
    scale: f32,
    /// Vorhandenes Blender-Skelett für reine Animationsdateien.
    target: Option<Target>,
}

fn one() -> f32 {
    1.0
}

#[derive(Deserialize)]
struct Target {
    bones: Vec<TargetBone>,
    placement: Option<[f32; 16]>,
}

#[derive(Deserialize)]
struct TargetBone {
    name: String,
    parent: i64,
    /// Ruhematrix, spaltenweise.
    rest: [f32; 16],
}

/// Drehung ohne Skalierung und Scherung. Gespiegelte Knochen kann Blender nicht
/// darstellen; die Spiegelung landet dann in der Skalierung der Haltung.
fn rigid(m: Mat4) -> Mat4 {
    let x = m.x_axis.truncate().normalize_or(Vec3::X);
    let y = m.y_axis.truncate();
    let y = (y - x * x.dot(y)).normalize_or(x.any_orthonormal_vector());
    Mat4::from_cols(x.extend(0.0), y.extend(0.0), x.cross(y).extend(0.0), m.w_axis)
}

/// Umrechnung nach Blender: rechts X, oben Z, hinten −Y, Einheit Meter.
fn to_blender(scene: &Scene, extra: f32) -> Mat4 {
    let (turn, size, origin) = pose::basis(scene, Vec3::X, Vec3::Z, Vec3::NEG_Y);
    Mat4::from_mat3(turn * (size * extra)) * Mat4::from_translation(-origin)
}

pub(crate) struct Rig {
    pub(crate) skeleton: Skeleton,
    placement: Mat4,
    /// Ruhematrizen in Blender (ohne Skalierung).
    pub(crate) rest: Vec<Mat4>,
}

impl Rig {
    pub(crate) fn new(skeleton: &Skeleton, placement: Mat4, c: Mat4) -> Self {
        let inverse = c.inverse();
        let world = pose::rest_pose(skeleton);
        let rest = skeleton
            .bones
            .iter()
            .zip(world)
            .map(|(b, w)| {
                let usable = b.inverse_world.determinant().abs() > 1e-12;
                let bind = if usable { b.inverse_world.inverse() } else { placement * w };
                rigid(c * bind * inverse)
            })
            .collect();
        Self { skeleton: skeleton.clone(), placement, rest }
    }

    /// Skelett aus Blender, zurückgerechnet in den Raum der Animationsdatei.
    fn from_blender(t: &Target, c: Mat4) -> Self {
        let inverse = c.inverse();
        let rest: Vec<Mat4> = t.bones.iter().map(|b| Mat4::from_cols_array(&b.rest)).collect();
        let bind: Vec<Mat4> = rest.iter().map(|r| inverse * *r * c).collect();
        let placement = t.placement.map_or(Mat4::IDENTITY, |p| inverse * Mat4::from_cols_array(&p) * c);
        let bones = t
            .bones
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let parent = usize::try_from(b.parent).ok().filter(|p| *p < rest.len() && *p != i);
                Bone {
                    name: b.name.clone(),
                    parent,
                    local: split(parent.map_or(placement, |p| bind[p]).inverse() * bind[i]),
                    inverse_world: bind[i].inverse(),
                }
            })
            .collect();
        Rig { skeleton: Skeleton { name: String::new(), bones }, placement, rest }
    }

    /// Reihenfolge, in der Eltern immer vor ihren Kindern stehen.
    fn order(&self) -> Vec<usize> {
        let bones = &self.skeleton.bones;
        let depth = |mut i: usize| {
            let mut d = 0;
            while let (Some(p), true) = (bones[i].parent, d < bones.len()) {
                i = p;
                d += 1;
            }
            d
        };
        let mut order: Vec<usize> = (0..bones.len()).collect();
        order.sort_by_cached_key(|&i| depth(i));
        order
    }

    /// Verschiebung (3), Drehung w x y z (4) und Skalierung (3) je Knochen und
    /// Bild, so wie Blender sie an einem Posenknochen erwartet.
    pub(crate) fn sample(&self, group: Option<&TrackGroup>, a: &Animation, fps: f32, c: Mat4) -> (usize, Vec<Vec<[f32; 10]>>) {
        let bones = &self.skeleton.bones;
        let frames = (a.duration * fps).round().clamp(0.0, 100_000.0) as usize + 1;
        let inverse = c.inverse();
        let placement = pose::placement(self.placement, &self.skeleton, group);
        let order = self.order();
        let mut out = vec![Vec::with_capacity(frames); bones.len()];
        let mut last = vec![Quat::IDENTITY; bones.len()];
        let mut posed = vec![Mat4::IDENTITY; bones.len()];
        for f in 0..frames {
            let time = (f as f32 / fps).min(a.duration);
            let clock = Clock { time, duration: a.duration, time_step: a.time_step, looped: false };
            let world = pose::world_pose(&self.skeleton, group, &clock);
            for &i in &order {
                let moved = c * (placement * world[i] * bones[i].inverse_world) * inverse;
                let want = moved * self.rest[i];
                // Lage dieses Knochens, wenn er nur seinem Elternteil folgt.
                let base = match bones[i].parent {
                    Some(p) => posed[p] * self.rest[p].inverse() * self.rest[i],
                    None => self.rest[i],
                };
                let usable = base.determinant().abs() > 1e-9 && want.is_finite();
                let own = if usable { base.inverse() * want } else { Mat4::IDENTITY };
                let (scale, mut q, t) = own.to_scale_rotation_translation();
                if !q.is_finite() || q.length_squared() < 0.5 {
                    q = last[i];
                }
                if q.dot(last[i]) < 0.0 {
                    q = -q;
                }
                last[i] = q;
                posed[i] = base * Mat4::from_scale_rotation_translation(scale, q, t);
                out[i].push([t.x, t.y, t.z, q.w, q.x, q.y, q.z, scale.x, scale.y, scale.z]);
            }
        }
        (frames, out)
    }

    fn animation(&self, pack: &mut Pack, group: &TrackGroup, a: &Animation, fps: f32, c: Mat4) -> Value {
        const NEUTRAL: [f32; 10] = [0., 0., 0., 1., 0., 0., 0., 1., 1., 1.];
        let (frames, all) = self.sample(Some(group), a, fps, c);
        let mut bones = Vec::new();
        for (b, rows) in self.skeleton.bones.iter().zip(&all) {
            // Kanäle weglassen, die durchgehend neutral sind; feste Werte nur einmal.
            let mut part = |from: usize, to: usize| -> Value {
                let calm = |w: &[f32; 10]| rows.iter().all(|r| (from..to).all(|k| (r[k] - w[k]).abs() < 1e-5));
                if calm(&NEUTRAL) {
                    return Value::Null;
                }
                let keep = if calm(&rows[0]) { 1 } else { rows.len() };
                pack.floats((from..to).flat_map(|k| rows[..keep].iter().map(move |r| r[k])))
            };
            let (l, q, z) = (part(0, 3), part(3, 7), part(7, 10));
            if !(l.is_null() && q.is_null() && z.is_null()) {
                bones.push(json!({"name": b.name, "loc": l, "rot": q, "scale": z}));
            }
        }
        json!({"name": a.name, "frames": frames, "duration": a.duration, "bones": bones})
    }
}

fn mesh_info(pack: &mut Pack, m: &Mesh, c: Mat4) -> Value {
    let turn = Mat3::from_mat4(c);
    let points = |v: &[Vec3]| -> Vec<f32> { v.iter().flat_map(|p| c.transform_point3(*p).to_array()).collect() };
    let mut material = vec![0u32; m.triangles.len()];
    for g in &m.groups {
        material[g.first..g.first + g.count].fill(g.material as u32);
    }
    let mut morphs = Vec::new();
    for x in &m.morphs {
        let goal: Vec<Vec3> = if x.deltas {
            x.positions.iter().zip(&m.positions).map(|(d, p)| *d + *p).collect()
        } else {
            x.positions.clone()
        };
        morphs.push(json!({"name": x.name, "positions": pack.floats(points(&goal))}));
    }
    // GR2 zählt Texturkoordinaten von oben, Blender von unten.
    let uvs: Vec<_> = m.uvs.iter().map(|u| pack.floats(u.iter().flat_map(|[u, v]| [*u, 1.0 - v]))).collect();
    json!({
        "name": m.name,
        "positions": pack.floats(points(&m.positions)),
        "normals": pack.floats(m.normals.iter().flat_map(|n| (turn * *n).normalize_or_zero().to_array())),
        "uvs": uvs,
        "colors": pack.floats(m.colors.iter().flatten().copied()),
        "triangles": pack.ints(m.triangles.iter().flatten().copied()),
        "triangle_material": pack.ints(material),
        "materials": m.materials,
        "bones": m.bone_names,
        "rigid": m.is_rigid(),
        "weights": pack.floats(m.weights.iter().flatten().copied()),
        "joints": pack.ints(m.joints.iter().flatten().map(|j| *j as u32)),
        "morphs": morphs,
    })
}

fn load(q: Load) -> Result<Vec<u8>, String> {
    let (_, mut s) = Scene::open(q.path.as_ref())?;
    // Bilder, die nicht in der Datei stecken, liegen oft daneben. DDS liest
    // der Kern selbst, weil Blender nicht jede Variante kennt.
    let folder = std::path::Path::new(&q.path).parent().unwrap_or("".as_ref());
    pictures::attach(&mut s, |name| pictures::find(folder, name));
    let s = s;
    let c = to_blender(&s, q.scale);
    let fps = q.fps.clamp(1.0, 1000.0);
    let mut pack = Pack::default();
    let mut warnings: Vec<String> = Vec::new();

    let beside = |name: &str| pictures::find(folder, name).and_then(|p| p.to_str().map(str::to_owned));
    let mut textures = Vec::new();
    for t in &s.textures {
        let name = file_name(&t.name);
        if t.rgba.is_empty() {
            if beside(&t.name).is_some() {
                textures.push(json!({"name": name, "pixels": null}));
                continue;
            }
            warnings.push(format!("Textur „{name}“: {}", t.note));
            textures.push(json!({"name": name, "pixels": null}));
            continue;
        }
        // Blender zählt Bildzeilen von unten.
        let rows = t.rgba.chunks_exact(t.width * 4).rev().flatten();
        let pixels = pack.floats(rows.map(|b| *b as f32 / 255.0));
        textures.push(json!({"name": name, "width": t.width, "height": t.height, "pixels": pixels}));
    }
    let materials: Vec<Value> = s
        .materials
        .iter()
        .map(|m| {
            let stored = m.texture.is_some_and(|t| !s.textures[t].rgba.is_empty());
            let file = if stored { None } else { beside(&m.image_name) };
            json!({"name": m.name, "texture": m.texture, "image": file_name(&m.image_name), "file": file})
        })
        .collect();
    let meshes: Vec<Value> = s.meshes.iter().map(|m| mesh_info(&mut pack, m, c)).collect();

    let mut models = Vec::new();
    let mut used = vec![false; s.animations.len()];
    let bound = |i: usize| s.models.is_empty() || s.models.iter().any(|m| m.meshes.contains(&i));
    let spare = (0..s.meshes.len()).filter(|i| !bound(*i)).count();
    if spare > 0 {
        warnings.push(format!("Netze ohne zugehöriges Modell wurden nicht geladen: {spare}"));
    }
    for m in &s.models_or_loose() {
        let placement = m.placement.matrix();
        let rig = m.skeleton.and_then(|k| s.skeletons.get(k)).map(|k| Rig::new(k, placement, c));
        let (mut animations, mut bones) = (Vec::new(), Vec::new());
        if let Some(rig) = &rig {
            for (i, a) in s.animations.iter().enumerate() {
                if let Some(g) = s.group_for(a, &s, m) {
                    used[i] = true;
                    animations.push(rig.animation(&mut pack, &s.groups[g], a, fps, c));
                }
            }
            let odd = |v: Vec3| (v.length() - 1.0).abs() > 0.02;
            let scaled = |b: &&Bone| [b.inverse_world.x_axis, b.inverse_world.y_axis].iter().any(|v| odd(v.truncate()));
            let count = rig.skeleton.bones.iter().filter(scaled).count();
            if count > 0 && rig.skeleton.bones.len() > 1 {
                warnings.push(format!(
                    "„{}“: {count} Knochen sind in Ruhe skaliert; Blender zeigt sie unskaliert.",
                    m.name
                ));
            }
            for (b, r) in rig.skeleton.bones.iter().zip(&rig.rest) {
                bones.push(json!({"name": b.name, "parent": b.parent, "rest": r.to_cols_array()}));
            }
        }
        models.push(json!({
            "name": m.name, "meshes": m.meshes, "bones": bones, "animations": animations,
            "placement": (c * placement * c.inverse()).to_cols_array(),
        }));
    }

    // Reine Animationsdatei: auf das in Blender gewählte Skelett anwenden.
    let target = q.target.as_ref().map(|t| Rig::from_blender(t, c));
    let mut loose = Vec::new();
    let mut unmatched: Vec<&str> = Vec::new();
    for (a, _) in s.animations.iter().zip(&used).filter(|(_, u)| !**u) {
        let best = target.as_ref().and_then(|rig| {
            let bones = &rig.skeleton.bones;
            let hits = |g: usize| bones.iter().filter(|b| s.groups[g].track(&b.name).is_some()).count();
            let g = a.groups.iter().copied().max_by_key(|&g| hits(g)).filter(|&g| hits(g) > 0)?;
            Some((rig, g))
        });
        match best {
            Some((rig, g)) => loose.push(rig.animation(&mut pack, &s.groups[g], a, fps, c)),
            None => unmatched.push(&a.name),
        }
    }

    // Morph-Verläufe stehen in Zahlenspuren mit dem Namen der Form.
    let mut morphs = Vec::new();
    for a in &s.animations {
        let frames = (a.duration * fps).round() as usize + 1;
        for (i, m) in s.meshes.iter().enumerate() {
            let mut keys = Vec::new();
            for shape in &m.morphs {
                let find = |g: &usize| s.groups[*g].vectors.iter().find(|v| v.name == shape.name && v.dimension == 1);
                let Some(track) = a.groups.iter().find_map(find) else { continue };
                let values = (0..frames).map(|f| {
                    let mut v = [0.0];
                    let time = (f as f32 / fps).min(a.duration);
                    track.curve.sample(time, a.duration, a.time_step, false, &mut v);
                    v[0]
                });
                keys.push(json!({"name": shape.name, "values": pack.floats(values)}));
            }
            if !keys.is_empty() {
                unmatched.retain(|n| *n != a.name);
                morphs.push(json!({"name": a.name, "mesh": i, "frames": frames, "keys": keys}));
            }
        }
    }
    if !unmatched.is_empty() {
        warnings.push(format!(
            "{} Animation(en) passen zu keinem Skelett. Wähle zuerst das passende Skelett aus und importiere dann erneut.",
            unmatched.len()
        ));
    }

    let info = json!({
        "tool": s.tool, "textures": textures, "materials": materials, "meshes": meshes, "models": models,
        "loose_animations": loose, "morph_animations": morphs, "warnings": warnings,
    });
    Ok(frame(&info, &pack.0))
}

// ---- Speichern -------------------------------------------------------------------

#[derive(Deserialize)]
struct Save {
    path: String,
    fps: f32,
    #[serde(default)]
    source: String,
    images: Vec<SaveImage>,
    materials: Vec<SaveMaterial>,
    models: Vec<SaveModel>,
}

#[derive(Deserialize)]
struct SaveImage {
    name: String,
    width: usize,
    height: usize,
    pixels: Span,
}

#[derive(Deserialize)]
struct SaveMaterial {
    name: String,
    image: Option<usize>,
}

#[derive(Deserialize)]
struct SaveModel {
    name: String,
    bones: Vec<TargetBone>,
    meshes: Vec<SaveMesh>,
    animations: Vec<SaveAnimation>,
}

#[derive(Deserialize)]
struct SaveMesh {
    name: String,
    positions: Span,
    /// Für jede Dreiecksecke: Punkt, Normale, Texturkoordinaten, Farbe.
    corner_vertex: Span,
    normals: Span,
    uvs: Vec<Span>,
    colors: Option<Span>,
    triangle_material: Span,
    materials: Vec<Option<usize>>,
    /// Knochen je Gewichtsgruppe; leer = alles hängt an `rigid_bone`.
    groups: Vec<String>,
    rigid_bone: String,
    weight_vertex: Span,
    weight_group: Span,
    weight_value: Span,
    morphs: Vec<SaveMorph>,
}

#[derive(Deserialize)]
struct SaveMorph {
    name: String,
    /// Beim Netz: Zielpositionen. Bei einer Animation: ein Wert je Bild.
    values: Span,
}

#[derive(Deserialize)]
struct SaveAnimation {
    name: String,
    frames: usize,
    /// Matrizen aller Knochen je Bild, spaltenweise, im Raum der Szene.
    poses: Span,
    morphs: Vec<SaveMorph>,
}

/// Zerlegt eine Matrix verlustfrei in Verschiebung, Drehung und Skalierung samt
/// Scherung (Polarzerlegung nach Higham).
pub fn split(m: Mat4) -> Transform {
    let a = Mat3::from_mat4(m);
    let position = m.w_axis.truncate();
    if a.determinant().abs() < 1e-12 {
        return Transform { position, rotation: Quat::IDENTITY, scale: a };
    }
    let mut r = a;
    for _ in 0..40 {
        let next = (r + r.inverse().transpose()) * 0.5;
        let change = (next - r).to_cols_array().iter().fold(0f32, |x, v| x.max(v.abs()));
        r = next;
        if change < 1e-7 {
            break;
        }
    }
    if r.determinant() < 0.0 {
        r *= -1.0;
    }
    let rotation = Quat::from_mat3(&r).normalize();
    let mut scale = Mat3::from_quat(rotation).transpose() * a;
    // Rundungsreste entfernen, damit unskalierte Knochen auch so gespeichert werden.
    if (scale - Mat3::IDENTITY).to_cols_array().iter().all(|v| v.abs() < 2e-5) {
        scale = Mat3::IDENTITY;
    }
    Transform { position, rotation, scale }
}

/// Lässt alle Bilder weg, die sich aus ihren Nachbarn geradlinig ergeben.
pub fn reduce(rows: &[Vec<f32>], step: f32, tolerance: f32, neutral: &[f32]) -> Curve {
    let near = |a: &[f32], b: &[f32], t: f32| a.iter().zip(b).all(|(x, y)| (x - y).abs() <= t);
    let Some(first) = rows.first() else { return Curve::Identity };
    if rows.iter().all(|r| near(r, first, tolerance)) {
        return if near(first, neutral, 1e-6) { Curve::Identity } else { Curve::Constant(first.clone()) };
    }
    let mut keys = vec![0];
    let mut at = 0;
    while at + 1 < rows.len() {
        let mut end = at + 1;
        while end + 1 < rows.len() {
            let next = end + 1;
            let fits = (at + 1..next).all(|k| {
                let f = (k - at) as f32 / (next - at) as f32;
                let line = rows[at].iter().zip(&rows[next]).map(|(a, b)| a + (b - a) * f);
                rows[k].iter().zip(line).all(|(v, l)| (l - v).abs() <= tolerance)
            });
            // Lange Strecken begrenzen den Aufwand auf ein vernünftiges Maß.
            if !fits || next - at > 240 {
                break;
            }
            end = next;
        }
        keys.push(end);
        at = end;
    }
    Curve::Spline {
        degree: 1,
        dim: first.len(),
        knots: keys.iter().map(|k| *k as f32 * step).collect(),
        controls: keys.iter().flat_map(|k| rows[*k].iter().copied()).collect(),
    }
}

/// Die vier stärksten Gewichte je Punkt, Summe 1. Punkte ohne Gewicht hängen
/// am ersten Knochen des Netzes.
fn strongest(m: &SaveMesh, count: usize, data: &[u8]) -> Result<Vec<Vec<(f32, u16)>>, String> {
    let mut all: Vec<Vec<(f32, u16)>> = vec![Vec::new(); count];
    let (points, groups) = (m.weight_vertex.words(data)?, m.weight_group.words(data)?);
    for ((v, g), w) in points.iter().zip(groups).zip(m.weight_value.floats(data)?) {
        if w > 0.0 && (g as usize) < m.groups.len() {
            if let Some(list) = all.get_mut(*v as usize) {
                list.push((w, g as u16));
            }
        }
    }
    for list in &mut all {
        list.sort_by(|a, b| b.0.total_cmp(&a.0));
        *list = list.iter().take(4).copied().collect();
        if list.is_empty() {
            list.push((1.0, 0));
        }
        let sum: f32 = list.iter().map(|x| x.0).sum();
        list.iter_mut().for_each(|x| x.0 /= sum);
    }
    Ok(all)
}

fn build_mesh(m: &SaveMesh, data: &[u8]) -> Result<Mesh, String> {
    let bad = || format!("Netz „{}“ ist unvollständig.", m.name);
    let vec3 = |s: Span| -> Result<Vec<Vec3>, String> {
        Ok(s.floats(data)?.chunks_exact(3).map(Vec3::from_slice).collect())
    };
    let points = vec3(m.positions)?;
    let corners = m.corner_vertex.words(data)?;
    let normals = vec3(m.normals)?;
    let uvs = m.uvs.iter().map(|u| u.floats(data)).collect::<Result<Vec<_>, _>>()?;
    let colors = m.colors.map(|c| c.floats(data)).transpose()?;
    let tri_material = m.triangle_material.words(data)?;
    let morphs = m.morphs.iter().map(|x| vec3(x.values)).collect::<Result<Vec<_>, _>>()?;
    let n = corners.len();
    let complete = normals.len() == n
        && uvs.iter().all(|u| u.len() == n * 2)
        && colors.as_ref().is_none_or(|c| c.len() == n * 4)
        && tri_material.len() * 3 == n
        && corners.iter().all(|c| (*c as usize) < points.len())
        && morphs.iter().all(|x| x.len() == points.len());
    if !complete {
        return Err(bad());
    }

    let skinned = !m.groups.is_empty();
    let weights = strongest(m, points.len(), data)?;
    let mut out = Mesh {
        name: m.name.clone(),
        uvs: vec![Vec::new(); uvs.len()],
        materials: m.materials.clone(),
        bone_names: if skinned { m.groups.clone() } else { vec![m.rigid_bone.clone()] },
        ..Default::default()
    };

    // Ecken mit gleichen Eigenschaften teilen sich einen Punkt.
    let mut known: HashMap<Vec<u32>, u32> = HashMap::new();
    let mut source = Vec::new();
    let mut index = Vec::with_capacity(n);
    for (i, &v) in corners.iter().enumerate() {
        let mut key = vec![v];
        key.extend(normals[i].to_array().map(|x| (x * 8192.0).round() as i32 as u32));
        uvs.iter().for_each(|u| key.extend([u[i * 2].to_bits(), u[i * 2 + 1].to_bits()]));
        if let Some(c) = &colors {
            key.extend(c[i * 4..i * 4 + 4].iter().map(|x| (x * 255.0).round() as u32));
        }
        let next = known.len() as u32;
        let id = *known.entry(key).or_insert(next);
        index.push(id);
        if id != next {
            continue;
        }
        source.push(v as usize);
        out.positions.push(points[v as usize]);
        out.normals.push(normals[i]);
        for (list, u) in out.uvs.iter_mut().zip(&uvs) {
            list.push([u[i * 2], 1.0 - u[i * 2 + 1]]);
        }
        if let Some(c) = &colors {
            out.colors.push(c[i * 4..i * 4 + 4].try_into().unwrap());
        }
        if skinned {
            let list = &weights[v as usize];
            out.weights.push(std::array::from_fn(|k| list.get(k).map_or(0.0, |x| x.0)));
            out.joints.push(std::array::from_fn(|k| list.get(k).map_or(0, |x| x.1)));
        }
    }
    for (x, all) in m.morphs.iter().zip(morphs) {
        let positions = source.iter().map(|&v| all[v]).collect();
        out.morphs.push(MorphTarget { name: x.name.clone(), positions, deltas: false });
    }

    // Dreiecke nach Material ordnen, jede Gruppe zusammenhängend.
    let mut order: Vec<usize> = (0..tri_material.len()).collect();
    order.sort_by_key(|&t| tri_material[t]);
    for &t in &order {
        let material = tri_material[t] as usize;
        out.triangles.push([index[t * 3], index[t * 3 + 1], index[t * 3 + 2]]);
        match out.groups.last_mut() {
            Some(g) if g.material == material => g.count += 1,
            _ => out.groups.push(Group { material, first: out.triangles.len() - 1, count: 1 }),
        }
    }
    Ok(out)
}

fn local(world: &[Mat4], parents: &[Option<usize>], i: usize) -> Transform {
    split(parents[i].map_or(world[i], |p| world[p].inverse() * world[i]))
}

fn build_tracks(m: &SaveModel, a: &SaveAnimation, parents: &[Option<usize>], step: f32, data: &[u8]) -> Result<TrackGroup, String> {
    let all: Vec<Mat4> = a.poses.floats(data)?.chunks_exact(16).map(Mat4::from_cols_slice).collect();
    let count = m.bones.len();
    if all.len() != a.frames * count || a.frames == 0 {
        return Err(format!("Animation „{}“ ist unvollständig.", a.name));
    }
    let mut tracks = Vec::with_capacity(count);
    for (i, bone) in m.bones.iter().enumerate() {
        let mut last = Quat::IDENTITY;
        let (mut p, mut r, mut z) = (Vec::new(), Vec::new(), Vec::new());
        for world in all.chunks_exact(count) {
            let t = local(world, parents, i);
            last = if t.rotation.dot(last) < 0.0 { -t.rotation } else { t.rotation };
            p.push(t.position.to_array().to_vec());
            r.push(last.to_array().to_vec());
            z.push(t.scale.transpose().to_cols_array().to_vec());
        }
        tracks.push(Track {
            name: bone.name.clone(),
            position: reduce(&p, step, 1e-5, &[0.0; 3]),
            rotation: reduce(&r, step, 2e-5, &[0.0, 0.0, 0.0, 1.0]),
            scale: reduce(&z, step, 1e-4, &[1., 0., 0., 0., 1., 0., 0., 0., 1.]),
        });
    }
    let mut vectors = Vec::new();
    for v in &a.morphs {
        let rows: Vec<Vec<f32>> = v.values.floats(data)?.into_iter().map(|x| vec![x]).collect();
        let curve = reduce(&rows, step, 1e-5, &[f32::NAN]);
        vectors.push(VectorTrack { name: v.name.clone(), dimension: 1, curve });
    }
    Ok(TrackGroup::new(m.name.clone(), tracks, vectors, Vec::new()))
}

fn save(q: Save, data: &[u8]) -> Result<Vec<u8>, String> {
    let step = 1.0 / q.fps.clamp(1.0, 1000.0);
    let mut s = Scene {
        source: q.source,
        tool: "Blender".into(),
        axes: Some(Axes { units_per_meter: 1.0, origin: Vec3::ZERO, right: Vec3::X, up: Vec3::Z, back: Vec3::NEG_Y }),
        ..Default::default()
    };
    for i in &q.images {
        let pixels = i.pixels.bytes(data)?;
        if i.width == 0 || i.height == 0 || pixels.len() != i.width * i.height * 4 {
            return Err(format!("Bild „{}“ ist unvollständig.", i.name));
        }
        // Blender zählt Zeilen von unten, GR2 von oben.
        let rgba = pixels.chunks_exact(i.width * 4).rev().flatten().copied().collect();
        s.textures.push(Texture { name: i.name.clone(), width: i.width, height: i.height, rgba, ..Default::default() });
    }
    for m in &q.materials {
        s.materials.push(Material { name: m.name.clone(), texture: m.image, ..Default::default() });
    }

    for m in &q.models {
        let rest: Vec<Mat4> = m.bones.iter().map(|b| Mat4::from_cols_array(&b.rest)).collect();
        let parents: Vec<Option<usize>> =
            m.bones.iter().map(|b| usize::try_from(b.parent).ok().filter(|p| *p < rest.len())).collect();
        let bones = m.bones.iter().enumerate().map(|(i, b)| Bone {
            name: b.name.clone(),
            parent: parents[i],
            local: local(&rest, &parents, i),
            inverse_world: rest[i].inverse(),
        });
        s.skeletons.push(Skeleton { name: m.name.clone(), bones: bones.collect() });
        let first = s.meshes.len();
        for mesh in &m.meshes {
            s.meshes.push(build_mesh(mesh, data)?);
        }
        s.models.push(Model {
            name: m.name.clone(),
            skeleton: Some(s.skeletons.len() - 1),
            placement: Transform::IDENTITY,
            meshes: (first..s.meshes.len()).collect(),
        });
        for a in &m.animations {
            s.groups.push(build_tracks(m, a, &parents, step, data)?);
            let (duration, group) = ((a.frames - 1).max(1) as f32 * step, s.groups.len() - 1);
            // Dieselbe Aktion auf mehreren Modellen bleibt eine Animation.
            if let Some(x) = s.animations.iter_mut().find(|x| x.name == a.name) {
                x.duration = x.duration.max(duration);
                x.groups.push(group);
            } else {
                s.animations.push(Animation { name: a.name.clone(), duration, time_step: step, groups: vec![group] });
            }
        }
    }

    let bytes = writer::write(&s);
    std::fs::write(&q.path, &bytes).map_err(|e| format!("Datei nicht schreibbar: {e}"))?;
    let info = json!({
        "bytes": bytes.len(), "models": s.models.len(), "meshes": s.meshes.len(),
        "triangles": s.meshes.iter().map(|m| m.triangles.len()).sum::<usize>(), "animations": s.animations.len(),
    });
    Ok(frame(&info, &[]))
}

// ---- C-Schnittstelle ---------------------------------------------------------------

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
enum Request {
    Load(Load),
    Save(Save),
}

/// Bearbeitet eine Anfrage; Fehler kommen als Klartext zurück.
pub fn handle(input: &[u8]) -> Result<Vec<u8>, String> {
    let broken = "Die Anfrage aus Blender ist beschädigt.";
    let n = u32::from_le_bytes(input.get(..4).ok_or(broken)?.try_into().unwrap()) as usize;
    let end = n.checked_add(4).ok_or(broken)?;
    let text = input.get(4..end).ok_or(broken)?;
    match serde_json::from_slice(text).map_err(|e| format!("{broken} ({e})"))? {
        Request::Load(q) => load(q),
        Request::Save(q) => save(q, &input[end..]),
    }
}

/// # Safety
/// `input` muss auf `length` lesbare Bytes zeigen, `out` und `out_length` auf
/// beschreibbare Plätze. Die Antwort wird mit `gr2_free` freigegeben.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gr2_call(input: *const u8, length: usize, out: *mut *mut u8, out_length: *mut usize) -> i32 {
    let input = unsafe { std::slice::from_raw_parts(input, length) };
    let answer = std::panic::catch_unwind(|| handle(input))
        .unwrap_or_else(|_| Err("Unerwarteter Fehler: Die Datei ist vermutlich beschädigt.".into()));
    let (code, bytes) = match answer {
        Ok(b) => (0, b),
        Err(e) => (1, e.into_bytes()),
    };
    let bytes = Box::leak(bytes.into_boxed_slice());
    unsafe {
        *out_length = bytes.len();
        *out = bytes.as_mut_ptr();
    }
    code
}

/// # Safety
/// Nur mit Zeiger und Länge aus genau einem `gr2_call` aufrufen.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gr2_free(data: *mut u8, length: usize) {
    drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(data, length)) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_is_lossless() {
        let shear = Mat3::from_cols(Vec3::new(2.0, 0.3, 0.0), Vec3::new(0.3, 1.0, 0.1), Vec3::new(0.0, 0.1, 0.5));
        let mirror = Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0));
        for m in [Mat4::from_rotation_y(2.1) * Mat4::from_mat3(shear), mirror] {
            assert!((split(m).matrix() - m).to_cols_array().iter().all(|v| v.abs() < 1e-5), "{m}");
        }
    }

    #[test]
    fn reduce_keeps_corners() {
        let rows: Vec<Vec<f32>> = (0..=20).map(|i| vec![if i < 10 { i as f32 } else { 20.0 - i as f32 }]).collect();
        let Curve::Spline { knots, controls, .. } = reduce(&rows, 0.1, 1e-4, &[0.0]) else { panic!() };
        assert_eq!(controls, [0.0, 10.0, 0.0]);
        assert_eq!(knots.len(), 3);
        assert_eq!(reduce(&[vec![1.0], vec![1.0]], 0.1, 1e-4, &[1.0]), Curve::Identity);
    }
}
