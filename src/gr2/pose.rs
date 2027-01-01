//! Vom Zeitpunkt zur Haltung: Knochen auswerten und Netze verformen.

use super::scene::{Mesh, Scene, Skeleton, TrackGroup, Transform};
use glam::{Mat3, Mat4, Quat, Vec3};

pub struct Clock {
    pub time: f32,
    pub duration: f32,
    pub time_step: f32,
    pub looped: bool,
}

fn local(group: Option<&TrackGroup>, name: &str, rest: &Transform, c: &Clock) -> Transform {
    let Some(track) = group.and_then(|g| g.track(name)) else { return *rest };
    let (mut p, mut q, mut s) = ([0.0; 3], [0.0, 0.0, 0.0, 1.0], [1., 0., 0., 0., 1., 0., 0., 0., 1.]);
    track.position.sample(c.time, c.duration, c.time_step, c.looped, &mut p);
    track.rotation.sample(c.time, c.duration, c.time_step, c.looped, &mut q);
    track.scale.sample(c.time, c.duration, c.time_step, c.looped, &mut s);
    Transform {
        position: Vec3::from_array(p),
        rotation: Quat::from_array(q),
        scale: Mat3::from_cols_array(&s).transpose(),
    }
}

/// Lage des Modells im Raum. Bewegt die Animation die Wurzel, zählt ihre eigene
/// Startposition: Die des Modells steckt dann schon in der Wurzelspur und würde
/// sonst doppelt wirken (liegende Tiere, schwebende Figuren).
pub fn placement(model: Mat4, skeleton: &Skeleton, group: Option<&TrackGroup>) -> Mat4 {
    let moves = |g: &&TrackGroup| skeleton.bones.iter().any(|b| b.parent.is_none() && g.track(&b.name).is_some());
    group.filter(moves).map_or(model, |g| g.placement.matrix())
}

/// Weltmatrizen aller Knochen, relativ zum Modell.
pub fn world_pose(skeleton: &Skeleton, group: Option<&TrackGroup>, clock: &Clock) -> Vec<Mat4> {
    let locals: Vec<Mat4> =
        skeleton.bones.iter().map(|b| local(group, &b.name, &b.local, clock).matrix()).collect();
    combine(skeleton, &locals)
}

pub fn rest_pose(skeleton: &Skeleton) -> Vec<Mat4> {
    let locals: Vec<Mat4> = skeleton.bones.iter().map(|b| b.local.matrix()).collect();
    combine(skeleton, &locals)
}

fn combine(skeleton: &Skeleton, locals: &[Mat4]) -> Vec<Mat4> {
    let mut world: Vec<Option<Mat4>> = vec![None; locals.len()];
    for start in 0..locals.len() {
        // Eltern stehen normalerweise vorn; andernfalls die Kette hochlaufen.
        let mut chain = vec![start];
        while let Some(p) = skeleton.bones[*chain.last().unwrap()].parent {
            if world[p].is_some() || chain.contains(&p) {
                break;
            }
            chain.push(p);
        }
        for &i in chain.iter().rev() {
            if world[i].is_none() {
                let parent = skeleton.bones[i].parent.and_then(|p| world[p]).unwrap_or(Mat4::IDENTITY);
                world[i] = Some(parent * locals[i]);
            }
        }
    }
    world.into_iter().map(Option::unwrap).collect()
}

/// Knochennummer im Skelett für jede Bindung des Netzes.
pub fn bind(mesh: &Mesh, skeleton: &Skeleton) -> Vec<Option<usize>> {
    mesh.bone_names.iter().map(|n| skeleton.bone(n)).collect()
}

/// Verformt Positionen und Normalen.
pub fn skin(mesh: &Mesh, skeleton: Option<&Skeleton>, world: &[Mat4], morphs: &[f32]) -> (Vec<Vec3>, Vec<Vec3>) {
    let mut positions = mesh.positions.clone();
    for (shape, &amount) in mesh.morphs.iter().zip(morphs) {
        if amount != 0.0 {
            for ((p, base), target) in positions.iter_mut().zip(&mesh.positions).zip(&shape.positions) {
                *p += if shape.deltas { *target } else { *target - *base } * amount;
            }
        }
    }
    let mut normals = mesh.normals.clone();
    let Some(skeleton) = skeleton else { return (positions, normals) };
    let palette: Vec<Mat4> = bind(mesh, skeleton)
        .iter()
        .map(|b| b.map_or(Mat4::IDENTITY, |i| world[i] * skeleton.bones[i].inverse_world))
        .collect();
    if palette.is_empty() {
        return (positions, normals);
    }
    let blend = |v: usize| -> Mat4 {
        if mesh.is_rigid() {
            return palette[0];
        }
        let mut m = Mat4::ZERO;
        for (&w, &j) in mesh.weights[v].iter().zip(&mesh.joints[v]) {
            if w > 0.0 {
                m += palette.get(j as usize).copied().unwrap_or(Mat4::IDENTITY) * w;
            }
        }
        if m == Mat4::ZERO { Mat4::IDENTITY } else { m }
    };
    for v in 0..positions.len() {
        let m = blend(v);
        positions[v] = m.transform_point3(positions[v]);
        if let Some(n) = normals.get_mut(v) {
            *n = m.transform_vector3(*n).normalize_or_zero();
        }
    }
    (positions, normals)
}

/// Umrechnung aus dem Koordinatensystem der Datei in Rechts/Oben/Hinten der
/// Zielanwendung (Meter). Liefert Drehung, Maßstab und Ursprung.
pub fn basis(scene: &Scene, right: Vec3, up: Vec3, back: Vec3) -> (Mat3, f32, Vec3) {
    let Some(a) = &scene.axes else { return (Mat3::IDENTITY, 1.0, Vec3::ZERO) };
    let turn = Mat3::from_cols(right, up, back) * Mat3::from_cols(a.right, a.up, a.back).transpose();
    (turn, 1.0 / a.units_per_meter, a.origin)
}
