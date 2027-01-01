//! Liest Dateien, schreibt sie neu, liest das Ergebnis und vergleicht alles.
use gr2_core::gr2::{container::GrFile, scene::Scene, writer};

fn main() {
    let mut a = std::env::args().skip(1);
    let out = std::path::PathBuf::from(a.next().unwrap());
    let mut bad = 0;
    for p in a {
        let Ok((_, s)) = Scene::open(p.as_ref()) else { continue };
        let bytes = writer::write(&s);
        let f = GrFile::parse(&bytes).unwrap();
        let t = Scene::from_file(&f).unwrap();
        let name = p.rsplit('/').next().unwrap();
        std::fs::write(out.join(name), &bytes).unwrap();
        let mut e = Vec::new();
        let mut check = |ok: bool, what: String| if !ok { e.push(what) };
        check(f.crc_ok, "CRC".into());
        check(s.meshes.len() == t.meshes.len() && s.skeletons.len() == t.skeletons.len(), "Anzahl".into());
        for (x, y) in s.meshes.iter().zip(&t.meshes) {
            check(x.positions == y.positions && x.normals == y.normals && x.uvs == y.uvs, format!("Netz {}", x.name));
            check(x.triangles == y.triangles && x.bone_names == y.bone_names && x.materials == y.materials, format!("Flächen {}", x.name));
            check(x.joints.len() == y.joints.len(), "Knochenbezug".into());
            let d = x.weights.iter().flatten().zip(y.weights.iter().flatten()).fold(0f32, |a, (p, q)| a.max((p - q).abs()));
            check(d < 0.006, format!("Gewichte {d}"));
            for (m, n) in x.morphs.iter().zip(&y.morphs) { check(m.positions == n.positions && m.name == n.name, "Morph".into()); }
        }
        for (x, y) in s.skeletons.iter().zip(&t.skeletons) {
            check(x.bones.iter().zip(&y.bones).all(|(a, b)| a.name == b.name && a.parent == b.parent && a.local == b.local && a.inverse_world == b.inverse_world), format!("Skelett {}", x.name));
        }
        for (x, y) in s.models.iter().zip(&t.models) { check(x.placement == y.placement && x.meshes == y.meshes && x.skeleton == y.skeleton, "Modell".into()); }
        for (x, y) in s.groups.iter().zip(&t.groups) {
            check(x.tracks.len() == y.tracks.len(), "Spuren".into());
            for k in &x.tracks { let l = y.track(&k.name); check(l.is_some_and(|l| l.rotation == k.rotation && l.position == k.position && l.scale == k.scale), format!("Spur {}", k.name)); }
        }
        for (x, y) in s.materials.iter().zip(&t.materials) { check(x.name == y.name && x.texture == y.texture, format!("Material {} {:?} {:?}", x.name, x.texture, y.texture)); }
        for (x, y) in s.textures.iter().zip(&t.textures) { check(x.rgba == y.rgba && x.name == y.name, format!("Textur {}", x.name)); }
        for (x, y) in s.animations.iter().zip(&t.animations) { check(x.name == y.name && x.duration == y.duration && x.groups == y.groups, "Animation".into()); }
        println!("{} {name} {} Bytes {:?}", if e.is_empty() { "gleich " } else { "ANDERS" }, bytes.len(), &e[..e.len().min(5)]);
        bad += !e.is_empty() as i32;
    }
    std::process::exit(bad.min(1));
}
