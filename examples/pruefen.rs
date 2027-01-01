//! Öffnet GR2-Dateien und prüft ihren Inhalt auf Plausibilität.
use gr2_core::gr2::{pose, scene::Scene};

fn main() {
    let mut failed = 0;
    for path in std::env::args().skip(1) {
        let name = path.rsplit('/').next().unwrap();
        let (file, s) = match Scene::open(path.as_ref()) {
            Ok(x) => x,
            Err(e) => {
                println!("FEHLER {name}: {e}");
                failed += 1;
                continue;
            }
        };
        let packed: Vec<_> = file.sections.iter().filter(|s| !s.data.is_empty()).map(|s| s.compression).collect();
        println!("{name}: CRC {} Packung {packed:?} Werkzeug {:?}", file.crc_ok, s.tool);
        for t in &s.textures {
            println!("   Textur {} {}x{} {} {}", t.name, t.width, t.height, t.encoding, t.note);
        }
        for m in &s.meshes {
            let bad_n = m.normals.iter().filter(|n| (n.length() - 1.0).abs() > 0.05).count();
            let bad_w = m.weights.iter().filter(|w| (w.iter().sum::<f32>() - 1.0).abs() > 0.02).count();
            let bad_j = m.joints.iter().zip(&m.weights).filter(|(j, w)| (0..4).any(|i| w[i] > 0.0 && j[i] as usize >= m.bone_names.len())).count();
            println!("   Netz {:?} v{} t{} uv{} morph{} knochen{} schlechte Normalen {bad_n} Gewichte {bad_w} Indizes {bad_j}", m.name, m.positions.len(), m.triangles.len(), m.uvs.len(), m.morphs.len(), m.bone_names.len());
        }
        for (i, k) in s.skeletons.iter().enumerate() {
            let place = s.models.iter().find(|m| m.skeleton == Some(i)).map_or(glam::Mat4::IDENTITY, |m| m.placement.matrix());
            let rest: Vec<_> = pose::rest_pose(k).into_iter().map(|w| place * w).collect();
            let worst = rest.iter().zip(&k.bones).map(|(w, b)| (*w * b.inverse_world - glam::Mat4::IDENTITY).to_cols_array().iter().fold(0f32, |a, v| a.max(v.abs()))).fold(0.0, f32::max);
            println!("   Skelett {i} {:?} {} Knochen, Abweichung Ruhehaltung {worst:.5}", k.name, k.bones.len());
        }
        for a in &s.animations {
            let mut unit = 0f32;
            let mut nan = false;
            for &g in &a.groups {
                for t in &s.groups[g].tracks {
                    if let gr2_core::gr2::curve::Curve::Spline { dim: 4, controls, .. } = &t.rotation {
                        for q in controls.chunks_exact(4) {
                            unit = unit.max((q.iter().map(|v| v * v).sum::<f32>().sqrt() - 1.0).abs());
                        }
                    }
                    for i in 0..=20 {
                        let mut p = [0.0; 3];
                        t.position.sample(a.duration * i as f32 / 20.0, a.duration, a.time_step, false, &mut p);
                        nan |= p.iter().any(|v| !v.is_finite() || v.abs() > 1e5);
                    }
                }
            }
            println!("   Animation {:?} {:.3}s Schritt {:.4} Gruppen {:?} Drehungsfehler {unit:.4} ungültig {nan}", a.name, a.duration, a.time_step, a.groups.iter().map(|&g| (s.groups[g].name.as_str(), s.groups[g].tracks.len())).collect::<Vec<_>>());
        }
    }
    std::process::exit(failed.min(1));
}
