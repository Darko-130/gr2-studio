//! Zeigt eine einzelne Knochenspur mit Rohformat.
use gr2_core::gr2::{container::Obj, curve::Curve, scene::Scene};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for p in &a[1..] {
        let (f, s) = Scene::open(p.as_ref()).unwrap();
        let root = f.root().unwrap();
        let find = |t: &Obj| t.text("Name") == a[0];
        for g in root.list("TrackGroups") { for t in g.list("TransformTracks").iter().filter(|t| find(t)) {
            let c = t.object("OrientationCurve").unwrap().object("CurveData").unwrap();
            let h = c.fields().next().unwrap().objects().remove(0);
            println!("{p} Format {:?} Grad {:?} Tabelle {:x?}", h.int("Format"), h.int("Degree"), c.int("ScaleOffsetTableEntries"));
        }}
        for g in &s.groups { if let Some(t) = g.track(&a[0]) {
            if let Curve::Spline { controls, knots, .. } = &t.rotation { for (q, k) in controls.chunks(4).zip(knots).take(6) { println!("   {k:.4} {q:.4?}"); } } else { println!("   {:?}", t.rotation); }
        }}
    }
}
