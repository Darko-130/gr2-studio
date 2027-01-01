//! Eine selbst erzeugte Beispielfigur, damit das Fenster nicht leer startet.
//! Sie läuft durch denselben Weg wie jede Datei: schreiben, dann lesen.

use glam::{EulerRot, Mat4, Quat, Vec3};
use gr2_core::blender::{reduce, split};
use gr2_core::gr2::scene::*;
use gr2_core::gr2::texture::Texture;
use gr2_core::gr2::writer;

const FPS: usize = 30;
/// Name, Elternteil, Gelenkposition in Metern.
const BONES: [(&str, i32, [f32; 3]); 21] = [
    ("Becken", -1, [0.0, 0.92, 0.0]),
    ("Bauch", 0, [0.0, 1.04, 0.0]),
    ("Brust", 1, [0.0, 1.20, 0.0]),
    ("Kopf", 2, [0.0, 1.50, 0.0]),
    ("Oberarm_L", 2, [0.23, 1.40, 0.0]),
    ("Unterarm_L", 4, [0.25, 1.13, 0.0]),
    ("Hand_L", 5, [0.26, 0.89, 0.02]),
    ("Oberarm_R", 2, [-0.23, 1.40, 0.0]),
    ("Unterarm_R", 7, [-0.25, 1.13, 0.0]),
    ("Hand_R", 8, [-0.26, 0.89, 0.02]),
    ("Oberschenkel_L", 0, [0.11, 0.88, 0.0]),
    ("Unterschenkel_L", 10, [0.12, 0.49, 0.01]),
    ("Fuss_L", 11, [0.12, 0.10, 0.0]),
    ("Oberschenkel_R", 0, [-0.11, 0.88, 0.0]),
    ("Unterschenkel_R", 13, [-0.12, 0.49, 0.01]),
    ("Fuss_R", 14, [-0.12, 0.10, 0.0]),
    ("Schal_1", 2, [0.0, 1.42, -0.13]),
    ("Schal_2", 16, [0.0, 1.30, -0.20]),
    ("Schal_3", 17, [0.0, 1.17, -0.25]),
    ("Schal_4", 18, [0.0, 1.04, -0.28]),
    ("Antenne", 3, [0.0, 1.80, 0.0]),
];

// Felder der Farbtafel: je ein Achtel der Texturbreite.
const BODY: usize = 0;
const JOINT: usize = 1;
const FACE: usize = 2;
const EYE: usize = 3;
const SCARF: usize = 4;
const TRIM: usize = 5;

fn bone(name: &str) -> usize {
    BONES.iter().position(|b| b.0 == name).unwrap()
}

fn at(name: &str) -> Vec3 {
    BONES[bone(name)].2.into()
}

#[derive(Default)]
struct Builder {
    mesh: Mesh,
}

impl Builder {
    fn point(&mut self, p: Vec3, n: Vec3, uv: [f32; 2], w: [f32; 4], j: [u16; 4]) -> u32 {
        let m = &mut self.mesh;
        m.positions.push(p);
        m.normals.push(n.normalize_or(Vec3::Y));
        m.uvs[0].push(uv);
        m.weights.push(w);
        m.joints.push(j);
        m.positions.len() as u32 - 1
    }

    /// Drehkörper entlang `a`→`b`; `shape` liefert Lage (0…1) und Radius.
    fn lathe(&mut self, a: Vec3, b: Vec3, shape: &[(f32, f32)], flat: f32, field: usize, owner: usize) {
        const SIDES: usize = 20;
        let axis = b - a;
        let turn = Quat::from_rotation_arc(Vec3::Y, axis.normalize());
        let start = self.mesh.positions.len() as u32;
        for (i, (h, r)) in shape.iter().enumerate() {
            let (p, q) = (shape[i.saturating_sub(1)], shape[(i + 1).min(shape.len() - 1)]);
            let slope = ((q.0 - p.0) * axis.length(), q.1 - p.1);
            for s in 0..=SIDES {
                let t = s as f32 / SIDES as f32 * std::f32::consts::TAU;
                let ring = Vec3::new(t.sin(), 0.0, t.cos() * flat);
                let n = turn * (Vec3::new(t.sin(), 0.0, t.cos() / flat) * slope.0 + Vec3::Y * -slope.1);
                let uv = [(field as f32 + 0.1 + 0.8 * s as f32 / SIDES as f32) / 8.0, 0.05 + 0.9 * h.clamp(0.0, 1.0)];
                let p = a + axis * *h + turn * (ring * *r);
                self.point(p, n, uv, [1.0, 0.0, 0.0, 0.0], [owner as u16, 0, 0, 0]);
            }
        }
        let row = SIDES as u32 + 1;
        for i in 0..shape.len() as u32 - 1 {
            for s in 0..SIDES as u32 {
                let k = start + i * row + s;
                self.mesh.triangles.push([k, k + 1, k + row]);
                self.mesh.triangles.push([k + 1, k + row + 1, k + row]);
            }
        }
    }

    /// Glied mit runden Enden.
    fn limb(&mut self, a: Vec3, b: Vec3, r0: f32, r1: f32, field: usize, owner: usize) {
        let len = a.distance(b);
        let mut shape = Vec::new();
        for i in 0..=5 {
            let t = i as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
            shape.push(((-r0 * t.cos()) / len, (r0 * t.sin()).max(1e-4)));
        }
        for i in 0..=5 {
            let t = i as f32 / 5.0 * std::f32::consts::FRAC_PI_2;
            shape.push((1.0 + r1 * t.sin() / len, (r1 * t.cos()).max(1e-4)));
        }
        self.lathe(a, b, &shape, 1.0, field, owner);
    }

    fn ball(&mut self, c: Vec3, r: f32, field: usize, owner: usize) {
        self.limb(c - Vec3::Y * r * 0.001, c + Vec3::Y * r * 0.001, r, r, field, owner);
    }
}

fn body() -> Builder {
    let mut b = Builder::default();
    b.mesh = Mesh { name: "Figur".into(), uvs: vec![Vec::new()], ..Default::default() };
    b.mesh.bone_names = BONES.iter().map(|x| x.0.to_owned()).collect();
    let up = Vec3::Y;
    b.lathe(at("Becken") - up * 0.09, at("Becken") + up * 0.07, &[(0.0, 0.001), (0.0, 0.10), (0.2, 0.15), (0.8, 0.15), (1.0, 0.10), (1.0, 0.001)], 0.75, BODY, 0);
    b.ball(at("Bauch"), 0.095, JOINT, 1);
    b.lathe(at("Brust") - up * 0.09, at("Brust") + up * 0.26, &[(0.0, 0.001), (0.0, 0.10), (0.08, 0.14), (0.6, 0.205), (0.85, 0.185), (1.0, 0.09), (1.0, 0.001)], 0.68, BODY, 2);
    b.limb(at("Kopf") - up * 0.06, at("Kopf") + up * 0.03, 0.05, 0.05, JOINT, 3);
    let h = at("Kopf") + up * 0.04;
    b.lathe(h, h + up * 0.24, &[(0.0, 0.001), (0.0, 0.10), (0.1, 0.14), (0.35, 0.165), (0.7, 0.16), (0.92, 0.115), (1.0, 0.05), (1.02, 0.001)], 0.95, FACE, 3);
    for x in [-1.0, 1.0] {
        b.ball(h + Vec3::new(0.062 * x, 0.12, 0.128), 0.03, EYE, 3);
        b.ball(h + Vec3::new(0.166 * x, 0.11, 0.0), 0.032, TRIM, 3);
    }
    b.limb(at("Antenne") - up * 0.05, at("Antenne") + up * 0.06, 0.008, 0.008, JOINT, 20);
    b.ball(at("Antenne") + up * 0.08, 0.026, TRIM, 20);
    for s in ["L", "R"] {
        let k = |n: &str| format!("{n}_{s}");
        let p = |n: &str| at(&k(n));
        let own = |n: &str| bone(&k(n));
        b.ball(p("Oberarm"), 0.062, JOINT, own("Oberarm"));
        b.limb(p("Oberarm").lerp(p("Unterarm"), 0.2), p("Oberarm").lerp(p("Unterarm"), 0.8), 0.052, 0.045, BODY, own("Oberarm"));
        b.ball(p("Unterarm"), 0.046, JOINT, own("Unterarm"));
        b.limb(p("Unterarm").lerp(p("Hand"), 0.22), p("Unterarm").lerp(p("Hand"), 0.82), 0.045, 0.05, TRIM, own("Unterarm"));
        b.limb(p("Hand"), p("Hand") - up * 0.07, 0.036, 0.04, JOINT, own("Hand"));
        b.ball(p("Oberschenkel"), 0.07, JOINT, own("Oberschenkel"));
        b.limb(p("Oberschenkel").lerp(p("Unterschenkel"), 0.18), p("Oberschenkel").lerp(p("Unterschenkel"), 0.84), 0.07, 0.056, BODY, own("Oberschenkel"));
        b.ball(p("Unterschenkel"), 0.056, JOINT, own("Unterschenkel"));
        b.limb(p("Unterschenkel").lerp(p("Fuss"), 0.18), p("Unterschenkel").lerp(p("Fuss"), 0.86), 0.055, 0.066, TRIM, own("Unterschenkel"));
        let f = p("Fuss") - up * 0.045;
        b.limb(f - Vec3::Z * 0.03, f + Vec3::Z * 0.13, 0.052, 0.048, BODY, own("Fuss"));
    }
    b.mesh.groups = vec![Group { material: 0, first: 0, count: b.mesh.triangles.len() }];
    b.mesh.materials = vec![Some(0)];
    b
}

/// Ein weiches Band, das über vier Knochen hinweg verbiegt.
fn scarf() -> Mesh {
    let mut b = Builder::default();
    b.mesh = Mesh { name: "Schal".into(), uvs: vec![Vec::new()], ..Default::default() };
    b.mesh.bone_names = ["Brust", "Schal_1", "Schal_2", "Schal_3", "Schal_4"].map(String::from).into();
    // Ring um den Hals.
    let c = at("Brust") + Vec3::Y * 0.25;
    let (rings, sides) = (28u32, 10u32);
    for i in 0..=rings {
        let t = i as f32 / rings as f32 * std::f32::consts::TAU;
        let out = Vec3::new(t.sin(), 0.0, t.cos());
        for s in 0..=sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            let n = out * a.cos() + Vec3::Y * a.sin();
            let uv = [(SCARF as f32 + 0.1 + 0.8 * s as f32 / sides as f32) / 8.0, i as f32 / rings as f32 * 0.9 + 0.05];
            b.point(c + out * 0.098 + n * Vec3::new(0.036, 0.042, 0.036), n, uv, [1.0, 0.0, 0.0, 0.0], [0; 4]);
        }
    }
    for i in 0..rings {
        for s in 0..sides {
            let k = i * (sides + 1) + s;
            b.mesh.triangles.push([k, k + sides + 1, k + 1]);
            b.mesh.triangles.push([k + 1, k + sides + 1, k + sides + 2]);
        }
    }
    // Hängendes Ende mit weichen Übergängen.
    let path = [at("Schal_1"), at("Schal_2"), at("Schal_3"), at("Schal_4"), at("Schal_4") + Vec3::new(0.0, -0.12, -0.02)];
    let rows = 25u32;
    let start = b.mesh.positions.len() as u32;
    for side in 0..2u32 {
        for i in 0..rows {
            let t = i as f32 / (rows - 1) as f32 * 3.999;
            let k = t as usize;
            let p = path[k].lerp(path[k + 1], t.fract());
            let along = (path[k + 1] - path[k]).normalize();
            let n = Vec3::X.cross(along) * if side == 0 { 1.0 } else { -1.0 };
            let f = (t - 0.5).clamp(0.0, 3.0);
            let (j, blend) = (f.floor().min(2.0), f - f.floor().min(2.0));
            for s in 0..=4u32 {
                let x = (s as f32 / 4.0 - 0.5) * (0.11 + 0.05 * t / 4.0);
                let uv = [(SCARF as f32 + 0.1 + 0.2 * s as f32) / 8.0, 0.05 + 0.9 * t / 4.0];
                let joints = [j as u16 + 1, j as u16 + 2, 0, 0];
                b.point(p + Vec3::X * x + n * 0.006, n, uv, [1.0 - blend, blend, 0.0, 0.0], joints);
            }
        }
    }
    for side in 0..2 {
        for i in 0..rows - 1 {
            for s in 0..4 {
                let k = start + (side * rows + i) * 5 + s;
                let (a, z) = if side == 0 { (k + 1, k + 5) } else { (k + 5, k + 1) };
                b.mesh.triangles.push([k, a, z]);
                b.mesh.triangles.push([k + 6, z, a]);
            }
        }
    }
    b.mesh.groups = vec![Group { material: 0, first: 0, count: b.mesh.triangles.len() }];
    b.mesh.materials = vec![Some(0)];
    b.mesh
}

fn palette() -> Texture {
    let size = 512;
    let colors: [[f32; 3]; 8] = [
        [236., 238., 242.],
        [62., 66., 76.],
        [36., 40., 50.],
        [92., 226., 236.],
        [226., 92., 60.],
        [246., 170., 58.],
        [90., 160., 220.],
        [120., 190., 120.],
    ];
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let field = x * 8 / size;
            let (u, v) = ((x % (size / 8)) as f32 / (size / 8) as f32, y as f32 / size as f32);
            let mut c = colors[field];
            let dark = |c: [f32; 3], f: f32| c.map(|v| v * f);
            match field {
                // Verkleidung mit feinen Fugen.
                BODY if (0.485..0.515).contains(&v) || (u - 0.5).abs() < 0.012 => c = dark(c, 0.72),
                JOINT if (v * 40.0).fract() < 0.35 => c = dark(c, 0.75),
                SCARF if (v * 9.0).fract() < 0.28 => c = [250., 226., 190.],
                TRIM if (0.10..0.14).contains(&v) || (0.86..0.90).contains(&v) => c = dark(c, 0.6),
                _ => {}
            }
            rgba.extend(c.map(|v| v as u8));
            rgba.push(255);
        }
    }
    Texture { name: "Farbtafel.png".into(), width: size, height: size, rgba, ..Default::default() }
}

/// Drehung eines Knochens (Grad um X, Y, Z) und Versatz des Beckens.
type Pose = (Vec3, Vec<(&'static str, [f32; 3])>);

fn walk(t: f32) -> Pose {
    let a = t * std::f32::consts::TAU;
    let s = a.sin();
    let knee = |phase: f32| 8.0 + 52.0 * (a + phase).cos().max(0.0).powi(2);
    let pi = std::f32::consts::PI;
    let sway = (a - 0.9).sin();
    (
        Vec3::new(0.0, -0.025 + 0.022 * (2.0 * a).cos(), 0.0),
        vec![
            ("Becken", [3.0, 7.0 * s, 0.0]),
            ("Bauch", [2.0, -5.0 * s, 0.0]),
            ("Brust", [2.0, -9.0 * s, 0.0]),
            ("Kopf", [-4.0, 6.0 * s, 0.0]),
            ("Oberschenkel_L", [-27.0 * s - 4.0, 0.0, 0.0]),
            ("Oberschenkel_R", [27.0 * s - 4.0, 0.0, 0.0]),
            ("Unterschenkel_L", [knee(0.0), 0.0, 0.0]),
            ("Unterschenkel_R", [knee(pi), 0.0, 0.0]),
            ("Fuss_L", [10.0 * s - 4.0, 0.0, 0.0]),
            ("Fuss_R", [-10.0 * s - 4.0, 0.0, 0.0]),
            ("Oberarm_L", [28.0 * s, 0.0, 7.0]),
            ("Oberarm_R", [-28.0 * s, 0.0, -7.0]),
            ("Unterarm_L", [-28.0 + 14.0 * s, 0.0, 0.0]),
            ("Unterarm_R", [-28.0 - 14.0 * s, 0.0, 0.0]),
            ("Schal_1", [14.0 + 5.0 * (2.0 * a).sin(), 0.0, 5.0 * s]),
            ("Schal_2", [10.0 + 7.0 * (2.0 * a - 0.7).sin(), 0.0, 6.0 * sway]),
            ("Schal_3", [6.0 + 9.0 * (2.0 * a - 1.4).sin(), 0.0, 7.0 * sway]),
            ("Schal_4", [4.0 + 11.0 * (2.0 * a - 2.1).sin(), 0.0, 8.0 * sway]),
            ("Antenne", [8.0 * (2.0 * a - 0.8).sin(), 0.0, 0.0]),
        ],
    )
}

fn wave(t: f32) -> Pose {
    let a = t * std::f32::consts::TAU;
    let raise = (1.0 - a.cos()).min(1.0) * 0.5 * (2.0 - (1.0 - a.cos()).min(1.0)) * 2.0;
    let flick = (a * 4.0).sin() * raise;
    (
        Vec3::new(0.0, 0.006 * a.sin(), 0.0),
        vec![
            ("Brust", [0.0, 0.0, -4.0 * raise]),
            ("Kopf", [0.0, 8.0 * raise, 7.0 * raise]),
            ("Oberarm_L", [0.0, 0.0, 7.0 + 118.0 * raise]),
            ("Unterarm_L", [-10.0 * (1.0 - raise), 0.0, 34.0 * raise + 24.0 * flick]),
            ("Hand_L", [0.0, 0.0, 16.0 * flick]),
            ("Oberarm_R", [2.0 * a.sin(), 0.0, -8.0]),
            ("Unterarm_R", [-12.0, 0.0, 0.0]),
            ("Schal_2", [3.0 * (a - 0.5).sin(), 0.0, 4.0 * a.sin()]),
            ("Schal_3", [3.0 * (a - 1.0).sin(), 0.0, 5.0 * (a - 0.5).sin()]),
            ("Schal_4", [3.0 * (a - 1.5).sin(), 0.0, 6.0 * (a - 1.0).sin()]),
            ("Antenne", [0.0, 0.0, 10.0 * flick]),
        ],
    )
}

fn hop(t: f32) -> Pose {
    let a = t * std::f32::consts::TAU;
    let air = a.sin().max(0.0);
    let crouch = (-a.sin()).max(0.0);
    let bend = 42.0 * crouch + 6.0;
    let mut turns = vec![
        ("Brust", [14.0 * crouch - 5.0 * air, 0.0, 0.0]),
        ("Kopf", [-10.0 * crouch, 0.0, 0.0]),
        ("Schal_1", [30.0 * air, 0.0, 0.0]),
        ("Schal_2", [24.0 * air, 0.0, 0.0]),
        ("Schal_3", [16.0 * air, 0.0, 0.0]),
        ("Antenne", [18.0 * (a - 0.6).cos(), 0.0, 0.0]),
    ];
    for (names, side) in [
        (["Oberschenkel_L", "Unterschenkel_L", "Fuss_L", "Oberarm_L", "Unterarm_L"], 1.0),
        (["Oberschenkel_R", "Unterschenkel_R", "Fuss_R", "Oberarm_R", "Unterarm_R"], -1.0),
    ] {
        turns.push((names[0], [-bend, 0.0, 0.0]));
        turns.push((names[1], [bend * 2.0, 0.0, 0.0]));
        turns.push((names[2], [-bend + 28.0 * air, 0.0, 0.0]));
        turns.push((names[3], [30.0 * crouch, 0.0, side * (10.0 + 80.0 * air)]));
        turns.push((names[4], [-20.0 - 20.0 * crouch, 0.0, 0.0]));
    }
    (Vec3::new(0.0, 0.34 * air - 0.20 * crouch, 0.0), turns)
}

fn animate(name: &str, seconds: f32, pose: fn(f32) -> Pose) -> (TrackGroup, Animation) {
    let frames = (seconds * FPS as f32).round() as usize;
    let step = 1.0 / FPS as f32;
    let mut tracks = Vec::new();
    for (i, (bone, parent, p)) in BONES.iter().enumerate() {
        let base = Vec3::from(*p) - if *parent < 0 { Vec3::ZERO } else { BONES[*parent as usize].2.into() };
        let (mut place, mut turn, mut last) = (Vec::new(), Vec::new(), Quat::IDENTITY);
        for f in 0..=frames {
            let (shift, turns) = pose(f as f32 / frames as f32);
            let r = turns.iter().find(|t| t.0 == *bone).map_or([0.0; 3], |t| t.1).map(f32::to_radians);
            let mut q = Quat::from_euler(EulerRot::YXZ, r[1], r[0], r[2]);
            if q.dot(last) < 0.0 {
                q = -q;
            }
            last = q;
            place.push((base + if i == 0 { shift } else { Vec3::ZERO }).to_array().to_vec());
            turn.push(q.to_array().to_vec());
        }
        tracks.push(Track {
            name: (*bone).into(),
            position: reduce(&place, step, 2e-4, &[0.0; 3]),
            rotation: reduce(&turn, step, 2e-4, &[0.0, 0.0, 0.0, 1.0]),
            scale: gr2_core::gr2::curve::Curve::Identity,
        });
    }
    let group = TrackGroup::new("Figur".into(), tracks, Vec::new(), Vec::new());
    (group, Animation { name: name.into(), duration: frames as f32 * step, time_step: step, groups: Vec::new() })
}

pub fn scene() -> Scene {
    let bones = BONES
        .iter()
        .map(|(name, parent, p)| {
            let world = Mat4::from_translation(Vec3::from(*p));
            let up = if *parent < 0 { Mat4::IDENTITY } else { Mat4::from_translation(BONES[*parent as usize].2.into()) };
            Bone {
                name: (*name).into(),
                parent: usize::try_from(*parent).ok(),
                local: split(up.inverse() * world),
                inverse_world: world.inverse(),
            }
        })
        .collect();
    let mut s = Scene {
        source: "Beispielfigur".into(),
        tool: "GR2 Studio".into(),
        axes: Some(Axes { units_per_meter: 1.0, origin: Vec3::ZERO, right: Vec3::X, up: Vec3::Y, back: Vec3::Z }),
        textures: vec![palette()],
        materials: vec![Material { name: "Farbtafel".into(), texture: Some(0), ..Default::default() }],
        skeletons: vec![Skeleton { name: "Figur".into(), bones }],
        meshes: vec![body().mesh, scarf()],
        ..Default::default()
    };
    s.models.push(Model {
        name: "Figur".into(),
        skeleton: Some(0),
        placement: Transform::IDENTITY,
        meshes: vec![0, 1],
    });
    for (name, seconds, pose) in [("Gehen", 1.2, walk as fn(f32) -> Pose), ("Winken", 3.0, wave), ("Hüpfen", 1.0, hop)] {
        let (group, mut animation) = animate(name, seconds, pose);
        animation.groups = vec![s.groups.len()];
        s.groups.push(group);
        s.animations.push(animation);
    }
    s
}

pub fn bytes() -> Vec<u8> {
    writer::write(&scene())
}

#[cfg(test)]
mod tests {
    use gr2_core::gr2::{container::GrFile, scene::Scene};

    #[test]
    fn demo_survives_the_round_trip() {
        let file = GrFile::parse(&super::bytes()).unwrap();
        assert!(file.crc_ok);
        let (s, original) = (Scene::from_file(&file).unwrap(), super::scene());
        assert_eq!(s.animations.len(), 3);
        assert_eq!(s.meshes[0].triangles, original.meshes[0].triangles);
        // Außenseiten: Flächennormalen zeigen in Richtung der Punktnormalen.
        for m in &s.meshes {
            let wrong = m.triangles.iter().filter(|t| {
                let [a, b, c] = t.map(|i| m.positions[i as usize]);
                (b - a).cross(c - a).dot(m.normals[t[0] as usize]) < -1e-9
            });
            assert!(wrong.count() * 50 < m.triangles.len(), "{}", m.name);
        }
    }
}
