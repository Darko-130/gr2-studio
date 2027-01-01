//! Schreibt geladene Szenen als GLB (glTF 2.0): Netze, Skelette, alle passenden
//! Animationen und die Bilder in einer Datei. Blender öffnet das ohne Plugin.

use crate::blender::Rig;
use crate::gr2::pose;
use crate::gr2::scene::*;
use glam::{Mat3, Mat4, Quat, Vec3};
use serde_json::{Map, Value, json};
use std::collections::HashMap;

const FLOAT: u32 = 5126;
const SHORT: u32 = 5123;
const INT: u32 = 5125;

#[derive(Default)]
struct Out {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    nodes: Vec<Value>,
    meshes: Vec<Value>,
    skins: Vec<Value>,
    images: Vec<Value>,
    textures: Vec<Value>,
    materials: Vec<Value>,
    animations: Vec<Value>,
    roots: Vec<usize>,
    warnings: Vec<String>,
}

fn push(list: &mut Vec<Value>, v: Value) -> usize {
    list.push(v);
    list.len() - 1
}

fn clean(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

impl Out {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        self.data.resize(self.data.len().next_multiple_of(4), 0);
        let mut v = json!({"buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len()});
        if let Some(t) = target {
            v["target"] = t.into();
        }
        self.data.extend(bytes);
        push(&mut self.views, v)
    }

    fn floats(&mut self, v: &[f32], kind: &str, width: usize, target: Option<u32>, limits: bool) -> usize {
        let bytes: Vec<u8> = v.iter().flat_map(|x| clean(*x).to_le_bytes()).collect();
        let view = self.view(&bytes, target);
        let mut a = json!({"bufferView": view, "componentType": FLOAT, "count": v.len() / width, "type": kind});
        if limits {
            let edge = |start: f32, f: fn(f32, f32) -> f32| -> Vec<f32> {
                (0..width).map(|k| v.iter().skip(k).step_by(width).fold(start, |a, b| f(a, clean(*b)))).collect()
            };
            a["min"] = edge(f32::MAX, f32::min).into();
            a["max"] = edge(f32::MIN, f32::max).into();
        }
        push(&mut self.accessors, a)
    }

    fn vectors(&mut self, v: impl Iterator<Item = Vec3>, limits: bool) -> usize {
        let v: Vec<f32> = v.flat_map(|p| p.to_array()).collect();
        self.floats(&v, "VEC3", 3, Some(34962), limits)
    }

    fn node(&mut self, name: &str, place: Mat4) -> usize {
        let (_, q, t) = place.to_scale_rotation_translation();
        let q = if q.is_finite() { q.normalize() } else { Quat::IDENTITY };
        push(&mut self.nodes, json!({"name": name, "translation": t.to_array().map(clean), "rotation": q.to_array()}))
    }

    fn adopt(&mut self, parent: usize, child: usize) {
        match self.nodes[parent]["children"].as_array_mut() {
            Some(list) => list.push(child.into()),
            None => self.nodes[parent]["children"] = json!([child]),
        }
    }
}

/// Eine Animation, deren Spuren von mehreren Figuren stammen können.
#[derive(Default)]
struct Motion {
    samplers: Vec<Value>,
    channels: Vec<Value>,
    times: Option<usize>,
    start: Option<usize>,
}

impl Motion {
    fn add(&mut self, out: &mut Out, node: usize, path: &str, rows: &[f32], width: usize, a: &Animation) {
        let kind = match path {
            "rotation" => "VEC4",
            "weights" => "SCALAR",
            _ => "VEC3",
        };
        // Unbewegte Spuren brauchen nur einen Schlüssel.
        let calm = rows.chunks_exact(width).all(|r| r.iter().zip(rows).all(|(a, b)| (a - b).abs() < 1e-6));
        let (input, rows) = if calm {
            let input = *self.start.get_or_insert_with(|| out.floats(&[0.0], "SCALAR", 1, None, true));
            (input, &rows[..width])
        } else {
            let input = *self.times.get_or_insert_with(|| {
                let times: Vec<f32> = (0..frames(a)).map(|f| time(a, f)).collect();
                out.floats(&times, "SCALAR", 1, None, true)
            });
            (input, rows)
        };
        let output = out.floats(rows, kind, if path == "weights" { 1 } else { width }, None, false);
        let sampler = push(&mut self.samplers, json!({"input": input, "output": output, "interpolation": "LINEAR"}));
        self.channels.push(json!({"sampler": sampler, "target": {"node": node, "path": path}}));
    }
}

fn rate(a: &Animation) -> f32 {
    if a.time_step > 0.0 && a.time_step < 0.03 { 60.0 } else { 30.0 }
}

fn frames(a: &Animation) -> usize {
    (a.duration * rate(a)).round().clamp(0.0, 100_000.0) as usize + 1
}

fn time(a: &Animation, frame: usize) -> f32 {
    (frame as f32 / rate(a)).min(a.duration)
}

/// Kurzer Name: ohne Pfad und ohne Endung des Zeichenprogramms.
fn label(name: &str, fallback: &str) -> String {
    let n = file_name(name);
    let n = match n.rsplit_once('.') {
        Some((a, b)) if !a.is_empty() && b.len() <= 4 && b.chars().all(|c| c.is_ascii_alphabetic()) => a,
        _ => n,
    };
    if n.is_empty() { fallback.to_owned() } else { n.to_owned() }
}

/// Ohne Alphakanal: Spiele legen dort oft Glanzwerte ab, und Blender würde die
/// Farben damit abdunkeln.
fn encode(t: &crate::gr2::texture::Texture) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    let mut e = png::Encoder::new(&mut png, t.width as u32, t.height as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    let rgb: Vec<u8> = t.rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    e.write_header().ok()?.write_image_data(&rgb).ok()?;
    Some(png)
}

fn material(out: &mut Out, s: &Scene, index: usize, pictures: &mut HashMap<usize, Option<usize>>) -> usize {
    let m = &s.materials[index];
    let picture = m.texture.and_then(|t| {
        *pictures.entry(t).or_insert_with(|| {
            let source = &s.textures[t];
            let name = label(&source.name, "Textur");
            let png = (!source.rgba.is_empty()).then(|| encode(source)).flatten();
            let Some(png) = png else {
                out.warnings.push(format!("Textur „{}“ fehlt", file_name(&source.name)));
                return None;
            };
            let view = out.view(&png, None);
            let image = push(&mut out.images, json!({"name": name, "mimeType": "image/png", "bufferView": view}));
            Some(push(&mut out.textures, json!({"source": image})))
        })
    });
    let mut surface = json!({"metallicFactor": 0.0, "roughnessFactor": 0.6});
    match picture {
        Some(p) => surface["baseColorTexture"] = json!({"index": p}),
        None => surface["baseColorFactor"] = json!([0.8, 0.8, 0.8, 1.0]),
    }
    let name = label(&m.name, "Material");
    push(&mut out.materials, json!({"name": name, "pbrMetallicRoughness": surface, "doubleSided": true}))
}

/// Legt ein Netz an. `c` bringt Punkte der Datei in den Raum des Knotens.
fn mesh(
    out: &mut Out,
    m: &Mesh,
    c: Mat4,
    skeleton: Option<&Skeleton>,
    mut material: impl FnMut(&mut Out, usize) -> usize,
) -> Option<usize> {
    let n = m.positions.len();
    if n == 0 || m.triangles.is_empty() {
        return None;
    }
    let turn = Mat3::from_mat4(c);
    let mut attributes = Map::new();
    attributes.insert("POSITION".into(), out.vectors(m.positions.iter().map(|p| c.transform_point3(*p)), true).into());
    if m.normals.len() == n {
        let normals = m.normals.iter().map(|v| (turn * *v).normalize_or(Vec3::Y));
        attributes.insert("NORMAL".into(), out.vectors(normals, false).into());
    }
    for (i, uv) in m.uvs.iter().filter(|u| u.len() == n).enumerate() {
        let a = out.floats(uv.as_flattened(), "VEC2", 2, Some(34962), false);
        attributes.insert(format!("TEXCOORD_{i}"), a.into());
    }
    if let Some(k) = skeleton {
        let bones: Vec<usize> = pose::bind(m, k).into_iter().map(|b| b.unwrap_or(0)).collect();
        let (mut joints, mut weights) = (Vec::with_capacity(n * 8), Vec::with_capacity(n * 4));
        for v in 0..n {
            let (mut j, mut w) = ([0u16; 4], [0.0f32; 4]);
            if m.is_rigid() {
                (j[0], w[0]) = (bones.first().copied().unwrap_or(0) as u16, 1.0);
            } else {
                for i in 0..4 {
                    let amount = m.weights[v][i];
                    if amount > 0.0 {
                        (j[i], w[i]) = (bones.get(m.joints[v][i] as usize).copied().unwrap_or(0) as u16, amount);
                    }
                }
                let sum: f32 = w.iter().sum();
                if sum > 0.0 { w = w.map(|x| x / sum) } else { w[0] = 1.0 }
            }
            joints.extend(j.iter().flat_map(|x| x.to_le_bytes()));
            weights.extend(w);
        }
        let view = out.view(&joints, Some(34962));
        let a = json!({"bufferView": view, "componentType": SHORT, "count": n, "type": "VEC4"});
        attributes.insert("JOINTS_0".into(), push(&mut out.accessors, a).into());
        attributes.insert("WEIGHTS_0".into(), out.floats(&weights, "VEC4", 4, Some(34962), false).into());
    }
    let mut targets = Vec::new();
    for shape in &m.morphs {
        let moves = shape.positions.iter().zip(&m.positions);
        let moves = moves.map(|(t, p)| turn * if shape.deltas { *t } else { *t - *p });
        targets.push(json!({"POSITION": out.vectors(moves, true)}));
    }

    // Außenseiten an den gespeicherten Normalen ausrichten.
    let facing = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|i| m.positions[i as usize]);
        m.normals.get(t[0] as usize).map_or(0.0, |v| (b - a).cross(c - a).dot(*v))
    };
    let (front, back) = m.triangles.iter().map(facing).fold((0, 0), |(f, b), x| (f + (x > 0.0) as u32, b + (x < 0.0) as u32));
    let flip = (back > front) != (turn.determinant() < 0.0);
    let mut parts = Vec::new();
    for g in &m.groups {
        let triangles = &m.triangles[g.first..g.first + g.count];
        let bytes: Vec<u8> = triangles
            .iter()
            .filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
            .flat_map(|t| if flip { [t[0], t[2], t[1]] } else { *t })
            .flat_map(u32::to_le_bytes)
            .collect();
        if bytes.is_empty() {
            continue;
        }
        let view = out.view(&bytes, Some(34963));
        let a = json!({"bufferView": view, "componentType": INT, "count": bytes.len() / 4, "type": "SCALAR"});
        let mut part = json!({"attributes": attributes, "indices": push(&mut out.accessors, a)});
        if let Some(x) = m.materials.get(g.material).copied().flatten() {
            part["material"] = material(out, x).into();
        }
        if !targets.is_empty() {
            part["targets"] = targets.clone().into();
        }
        parts.push(part);
    }
    if parts.is_empty() {
        return None;
    }
    let mut info = json!({"name": label(&m.name, "Netz"), "primitives": parts});
    if !targets.is_empty() {
        info["weights"] = vec![0.0; targets.len()].into();
        info["extras"] = json!({"targetNames": m.morphs.iter().map(|x| &x.name).collect::<Vec<_>>()});
    }
    Some(push(&mut out.meshes, info))
}

/// Alle Szenen in einer Datei; Animationen wirken auf jede passende Figur.
/// Liefert die Datei und Hinweise auf Fehlendes.
pub fn write(scenes: &[&Scene]) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut out = Out::default();
    let clips: Vec<(&Scene, &Animation)> = scenes.iter().flat_map(|s| s.animations.iter().map(move |a| (*s, a))).collect();
    let mut motions: Vec<Motion> = clips.iter().map(|_| Motion::default()).collect();

    for s in scenes {
        let (turn, size, origin) = pose::basis(s, Vec3::X, Vec3::Y, Vec3::Z);
        let c = Mat4::from_mat3(turn * size) * Mat4::from_translation(-origin);
        let models = s.models_or_loose();
        let spare = (0..s.meshes.len()).filter(|i| !models.iter().any(|m| m.meshes.contains(i))).count();
        if spare > 0 {
            out.warnings.push(format!("{spare} Netze ohne Modell ausgelassen"));
        }
        let (mut materials, mut pictures) = (HashMap::new(), HashMap::new());
        for model in &models {
            let name = label(&model.name, "Figur");
            let rig = model.skeleton.and_then(|k| s.skeletons.get(k)).filter(|k| !k.bones.is_empty());
            let rig = rig.map(|k| Rig::new(k, model.placement.matrix(), c));
            // Ein einzelner Knochen ist nur die Lage eines Gegenstands.
            let armature = rig.as_ref().filter(|r| r.skeleton.bones.len() > 1);
            let (mut bones, mut rest) = (Vec::new(), Vec::new());
            let (mut skin, mut holder, mut inner) = (None, None, c);
            if let Some(r) = armature {
                let top = out.node(&name, Mat4::IDENTITY);
                for (i, b) in r.skeleton.bones.iter().enumerate() {
                    let local = b.parent.map_or(Mat4::IDENTITY, |p| r.rest[p].inverse()) * r.rest[i];
                    rest.push(local);
                    bones.push(out.node(&b.name, local));
                }
                for (i, b) in r.skeleton.bones.iter().enumerate() {
                    out.adopt(b.parent.map_or(top, |p| bones[p]), bones[i]);
                }
                let inverse: Vec<f32> = r.rest.iter().flat_map(|m| m.inverse().to_cols_array()).collect();
                let inverse = out.floats(&inverse, "MAT4", 16, None, false);
                skin = Some(push(&mut out.skins, json!({"name": name, "joints": bones, "inverseBindMatrices": inverse})));
                holder = Some(top);
            } else if let Some(r) = &rig {
                let node = out.node(&name, r.rest[0]);
                (bones, rest) = (vec![node], vec![r.rest[0]]);
                inner = r.rest[0].inverse() * c;
                holder = Some(node);
            }
            out.roots.extend(holder);

            for &i in &model.meshes {
                let source = &s.meshes[i];
                let skeleton = armature.map(|r| &r.skeleton);
                let made = mesh(&mut out, source, inner, skeleton, |out, m| {
                    *materials.entry(m).or_insert_with(|| material(out, s, m, &mut pictures))
                });
                let Some(made) = made else { continue };
                let node = out.node(&label(&source.name, "Netz"), Mat4::IDENTITY);
                out.nodes[node]["mesh"] = made.into();
                if let Some(x) = skin {
                    out.nodes[node]["skin"] = x.into();
                }
                match holder {
                    Some(h) => out.adopt(h, node),
                    None => out.roots.push(node),
                }
                if source.colors.iter().any(|c| *c != source.colors[0]) {
                    out.warnings.push(format!("Punktfarben von „{}“ ausgelassen", label(&source.name, "Netz")));
                }
                shapes(&mut out, source, node, &clips, &mut motions);
            }
            let Some(r) = &rig else { continue };
            for ((from, a), motion) in clips.iter().zip(&mut motions) {
                let Some(g) = from.group_for(a, s, model) else { continue };
                let (_, all) = r.sample(Some(&from.groups[g]), a, rate(a), c);
                for ((rows, rest), &node) in all.iter().zip(&rest).zip(&bones) {
                    let (_, turn, at) = rest.to_scale_rotation_translation();
                    let (mut t, mut q, mut z) = (Vec::new(), Vec::new(), Vec::new());
                    for v in rows {
                        t.extend((at + turn * Vec3::new(v[0], v[1], v[2])).to_array());
                        q.extend((turn * Quat::from_xyzw(v[4], v[5], v[6], v[3])).normalize().to_array());
                        z.extend([v[7], v[8], v[9]]);
                    }
                    motion.add(&mut out, node, "translation", &t, 3, a);
                    motion.add(&mut out, node, "rotation", &q, 4, a);
                    motion.add(&mut out, node, "scale", &z, 3, a);
                }
            }
        }
    }

    if out.roots.is_empty() {
        return Err("Es ist keine Figur geladen. Öffne zuerst die Datei mit dem Modell.".into());
    }
    let mut used: HashMap<String, usize> = HashMap::new();
    let mut unmatched = 0;
    for (i, ((_, a), m)) in clips.iter().zip(motions).enumerate() {
        if m.channels.is_empty() {
            unmatched += 1;
            continue;
        }
        let mut name = label(&a.name, &format!("Animation {}", i + 1));
        let count = used.entry(name.clone()).or_default();
        *count += 1;
        if *count > 1 {
            name = format!("{name} {count}");
        }
        out.animations.push(json!({"name": name, "samplers": m.samplers, "channels": m.channels}));
    }
    if unmatched > 0 {
        out.warnings.push(format!("{unmatched} Animation(en) passen zu keiner geladenen Figur"));
    }
    out.warnings.sort();
    out.warnings.dedup();
    let warnings = std::mem::take(&mut out.warnings);
    Ok((finish(out)?, warnings))
}

/// Formen (Morphs) werden über Zahlenspuren gleichen Namens bewegt.
fn shapes(out: &mut Out, m: &Mesh, node: usize, clips: &[(&Scene, &Animation)], motions: &mut [Motion]) {
    if m.morphs.is_empty() {
        return;
    }
    for ((from, a), motion) in clips.iter().zip(motions) {
        let find = |name: &str| {
            let mut all = a.groups.iter().flat_map(|&g| &from.groups[g].vectors);
            all.find(|v| v.name == name && v.dimension == 1)
        };
        let tracks: Vec<_> = m.morphs.iter().map(|x| find(&x.name)).collect();
        if tracks.iter().all(Option::is_none) {
            continue;
        }
        let mut rows = Vec::new();
        for f in 0..frames(a) {
            for t in &tracks {
                let mut v = [0.0];
                if let Some(t) = t {
                    t.curve.sample(time(a, f), a.duration, a.time_step, false, &mut v);
                }
                rows.push(v[0]);
            }
        }
        motion.add(out, node, "weights", &rows, tracks.len(), a);
    }
}

fn finish(mut out: Out) -> Result<Vec<u8>, String> {
    out.data.resize(out.data.len().next_multiple_of(4), 0);
    let mut info = json!({
        "asset": {"version": "2.0", "generator": "GR2 Studio"},
        "scene": 0,
        "scenes": [{"nodes": out.roots}],
        "nodes": out.nodes,
        "buffers": [{"byteLength": out.data.len()}],
    });
    // Leere Listen sind in glTF nicht erlaubt.
    for (name, list) in [
        ("bufferViews", out.views),
        ("accessors", out.accessors),
        ("meshes", out.meshes),
        ("skins", out.skins),
        ("images", out.images),
        ("textures", out.textures),
        ("materials", out.materials),
        ("animations", out.animations),
    ] {
        if !list.is_empty() {
            info[name] = list.into();
        }
    }
    if out.data.is_empty() {
        info.as_object_mut().unwrap().remove("buffers");
    }
    let mut text = info.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let total = 12 + 8 + text.len() + if out.data.is_empty() { 0 } else { 8 + out.data.len() };
    let total = u32::try_from(total).map_err(|_| "Die Datei würde größer als 4 GB.")?;
    let mut file = Vec::with_capacity(total as usize);
    file.extend(b"glTF");
    file.extend(2u32.to_le_bytes());
    file.extend(total.to_le_bytes());
    file.extend((text.len() as u32).to_le_bytes());
    file.extend(b"JSON");
    file.extend(text);
    if !out.data.is_empty() {
        file.extend((out.data.len() as u32).to_le_bytes());
        file.extend(b"BIN\0");
        file.extend(out.data);
    }
    Ok(file)
}
