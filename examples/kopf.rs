//! Zeigt Standardwerte und Reihenfolge der Spuren einer GR2-Datei.
use gr2_core::gr2::scene::Scene;

fn main() {
    for p in std::env::args().skip(1) {
        println!("== {}", p.rsplit('/').next().unwrap());
        let (f, s) = Scene::open(p.as_ref()).unwrap();
        let r = f.root().unwrap();
        for g in s.groups.iter().take(2) {
            let v: Vec<_> = g.tracks.iter().map(|t| t.name.clone()).collect();
            let sorted = |k: fn(&str) -> String| v.windows(2).all(|w| k(&w[0]) <= k(&w[1]));
            println!(
                "{} klein {} groß {} genau {} flags {:x} loop {:?}",
                g.name,
                sorted(|s| s.to_lowercase()),
                sorted(|s| s.to_uppercase()),
                sorted(|s| s.into()),
                g.flags,
                g.loop_translation
            );
        }
        for a in r.list("Animations").iter().take(1) {
            println!("anim {:?} {:?} {:?}", a.int("Oversampling"), a.int("DefaultLoopCount"), a.int("Flags"));
        }
        for g in r.list("TrackGroups").iter().take(1) {
            for t in g.list("TransformTracks").iter().take(3) {
                println!("{} {:?}", t.text("Name"), t.int("Flags"));
            }
            println!("lod {}", g.list("TransformLODErrors").len());
            for t in g.list("VectorTracks") {
                println!("vec {} {:?} {:?}", t.text("Name"), t.int("TrackKey"), t.int("Dimension"));
            }
        }
        for m in r.list("Meshes").iter().take(2) {
            let v = m.object("PrimaryVertexData").unwrap();
            if let Some(x) = v.list("Vertices").first() {
                println!("{:?}", x.ty.members.iter().map(|m| (m.name.as_str(), m.kind, m.width)).collect::<Vec<_>>());
            }
            println!("{:?}", v.field("VertexComponentNames").unwrap().string_list());
        }
        for k in r.list("Skeletons").iter().take(1) {
            println!("LODType {:?} bone0 lod {:?}", k.int("LODType"), k.list("Bones")[0].float("LODError"));
        }
        for m in r.list("Materials").iter().take(3) {
            let maps: Vec<_> = m.list("Maps").iter().map(|x| x.text("Usage")).collect();
            println!("Mat {} maps {maps:?} tex {}", m.text("Name"), m.object("Texture").is_some());
        }
        println!("{:?}", s.axes.as_ref().map(|a| (a.units_per_meter, a.right, a.up, a.back)));
    }
}
