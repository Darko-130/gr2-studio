//! Vergleicht dieselbe Bewegung aus zwei verschieden gepackten Dateien.
use gr2_core::gr2::{pose::{self, Clock}, scene::Scene};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let open = |p: &str| Scene::open(p.as_ref()).unwrap_or_else(|e| panic!("{p}: {e}")).1;
    let (model, x, y) = (open(&a[0]), open(&a[1]), open(&a[2]));
    let skeleton = model.skeletons.iter().max_by_key(|s| s.bones.len()).unwrap();
    let rest = pose::rest_pose(skeleton);
    let mut n = 0;
    for (b, w) in skeleton.bones.iter().zip(&rest) {
        let d = (*w * b.inverse_world - glam::Mat4::IDENTITY).to_cols_array().iter().fold(0f32, |a, v| a.max(v.abs()));
        if d > 0.01 {
            n += 1;
            if n < 6 { println!("Ruhe {} {d} lokal {:?} inv {:?}", b.name, b.local, b.inverse_world); }
        }
    }
    println!("{n} von {} Knochen weichen in Ruhe ab", rest.len());
    let m = &model;
    let run = |s: &Scene, t: f32| {
        let an = &s.animations[0];
        let g = an.groups.iter().copied().max_by_key(|&g| s.groups[g].tracks.len()).map(|g| &s.groups[g]);
        pose::world_pose(skeleton, g, &Clock { time: t * an.duration, duration: an.duration, time_step: an.time_step, looped: false })
    };
    let skinned: std::collections::HashSet<usize> = m.meshes.iter().flat_map(|x| pose::bind(x, skeleton)).flatten().collect();
    let mut list: Vec<(f32, f32, String)> = Vec::new();
    for (k, b) in skeleton.bones.iter().enumerate() {
        let Some(parent) = b.parent else { continue };
        if !skinned.contains(&k) { continue }
        let (mut worst, mut moved) = (0f32, 0f32);
        let first = run(&x, 0.0);
        for i in 0..=60 {
            let t = i as f32 / 60.0;
            let (p, q) = (run(&x, t), run(&y, t));
            let rel = |w: &[glam::Mat4]| w[parent].inverse() * w[k];
            let diff = |a: glam::Mat4, b: glam::Mat4| (a - b).to_cols_array()[..12].iter().fold(0f32, |a, v| a.max(v.abs()));
            worst = worst.max(diff(rel(&p), rel(&q)));
            moved = moved.max(diff(rel(&p), rel(&first)));
        }
        list.push((worst, moved, b.name.clone()));
    }
    list.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("Knochen {}: schlechteste {:?}", list.len(), &list[..8.min(list.len())]);
    println!("Mittel {:.5}", list.iter().map(|l| l.0).sum::<f32>() / list.len() as f32);
}
