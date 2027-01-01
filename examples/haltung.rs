//! Schreibt die verformten Punkte aller Netze eines Modells in Blender-Achsen.
//! Aufruf: haltung <Modelldatei> <Animationsdatei> <Ausgabe> <Nummer> <Zeit> [<Zeit> …]
use glam::Vec3;
use gr2_core::gr2::{
    pose::{self, Clock},
    scene::Scene,
};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let model = Scene::open(a[0].as_ref()).unwrap().1;
    let anims = Scene::open(a[1].as_ref()).unwrap().1;
    let (turn, size, origin) = pose::basis(&model, Vec3::X, Vec3::Z, Vec3::NEG_Y);
    let mut out = Vec::new();
    for time in &a[4..] {
        let time: f32 = time.parse().unwrap();
        for m in &model.models {
            let Some(k) = m.skeleton.map(|k| &model.skeletons[k]) else { continue };
            let an = a[3].parse::<usize>().ok().and_then(|n| anims.animations.get(n));
            let group = an.and_then(|an| anims.group_for(an, &model, m)).map(|g| &anims.groups[g]);
            let place = pose::placement(m.placement.matrix(), k, group);
            let world = match an {
                Some(an) => {
                    let clock = Clock { time, duration: an.duration, time_step: an.time_step, looped: false };
                    pose::world_pose(k, group, &clock)
                }
                None => pose::rest_pose(k),
            };
            let world: Vec<_> = world.into_iter().map(|w| place * w).collect();
            for &i in &m.meshes {
                for p in pose::skin(&model.meshes[i], Some(k), &world, &[]).0 {
                    let p = turn * (p - origin) * size;
                    out.extend(p.to_array().iter().flat_map(|v| v.to_le_bytes()));
                }
            }
        }
    }
    std::fs::write(&a[2], out).unwrap();
}
