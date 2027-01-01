//! Verändert Dateien zufällig und prüft, dass nichts abstürzt oder hängt.
//! Aufruf: stress <Sekunden> <Dateien …>
use gr2_core::blender::handle;
use gr2_core::gr2::{container::GrFile, scene::Scene};
use std::time::{Duration, Instant};

fn main() {
    let mut a = std::env::args().skip(1);
    let limit = Duration::from_secs(a.next().unwrap().parse().unwrap());
    let files: Vec<Vec<u8>> = a.map(|p| std::fs::read(p).unwrap()).collect();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    std::panic::set_hook(Box::new(|i| println!("ABSTURZ {i}")));
    let start = Instant::now();
    let (mut runs, mut read, mut crashed, mut slowest) = (0, 0, 0, Duration::ZERO);
    while start.elapsed() < limit && crashed < 5 {
        let mut b = files[random() % files.len()].clone();
        for _ in 0..1 + random() % 6 {
            // Bevorzugt den Kopf treffen, dort stehen Größen und Zeiger.
            let span = if random() % 2 == 0 { b.len().min(456) } else { b.len() };
            let i = 16 + random() % (span - 16);
            b[i] = if random() % 3 == 0 { 0xff } else { random() as u8 };
        }
        let one = Instant::now();
        std::fs::write(std::env::temp_dir().join("gr2-stress-letzte.gr2"), &b).unwrap();
        let result = std::panic::catch_unwind(|| GrFile::parse(&b).and_then(|f| Scene::from_file(&f)).is_ok());
        slowest = slowest.max(one.elapsed());
        runs += 1;
        match result {
            Ok(ok) => read += ok as usize,
            Err(_) => crashed += 1,
        }
    }
    let _ = handle(&[1, 2, 3]);
    println!("{runs} Versuche, {read} trotzdem lesbar, {crashed} Abstürze, langsamster {slowest:?}");
    std::process::exit(crashed.min(1));
}
