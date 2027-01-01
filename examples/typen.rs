//! Zeigt die in einer GR2-Datei gespeicherten Feldnamen als Baum.
use gr2_core::gr2::container::{GrFile, Loc, Kind};
use std::collections::HashSet;

fn show(f: &GrFile, at: Loc, depth: usize, seen: &mut HashSet<Loc>) {
    if !seen.insert(at) { return }
    for m in &f.type_at(at).unwrap().members {
        println!("{}{} {} x{} @{}", "  ".repeat(depth), m.name, m.kind.label(), m.width, m.at);
        if let (Some(t), true) = (m.target, m.kind != Kind::EmptyReference) { show(f, t, depth + 1, seen); }
    }
}
fn main() {
    let p = std::env::args().nth(1).unwrap();
    let f = GrFile::open(p.as_ref()).unwrap();
    println!("Version {} Kennung {:#x}", f.version, f.tag);
    show(&f, f.root_type(), 0, &mut HashSet::new());
}
