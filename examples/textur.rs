//! Prüfhilfe: Größe, Format und Farben in der linken oberen Ecke jeder Textur.
use gr2_core::gr2::scene::Scene;

fn main() {
    for path in std::env::args().skip(1) {
        let Ok((_, scene)) = Scene::open(path.as_ref()) else {
            println!("{path}: nicht lesbar");
            continue;
        };
        for t in &scene.textures {
            println!("{} {}x{} {} {}", t.name, t.width, t.height, t.encoding, t.note);
            for y in (0..32.min(t.height)).step_by(4) {
                let row: Vec<_> = (0..32.min(t.width)).step_by(4).filter_map(|x| {
                    let i = (y * t.width + x) * 4;
                    t.rgba.get(i..i + 3).map(|p| format!("{:02x}{:02x}{:02x}", p[0], p[1], p[2]))
                }).collect();
                println!("  {}", row.join(" "));
            }
        }
    }
}
