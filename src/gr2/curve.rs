//! Animationskurven: Entpacken aller 19 Speicherformen und Auswerten als
//! B-Spline vom Grad 0 bis 3. Formeln und Konstanten: MECHANICS.md.

use super::container::Obj;

#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// Kein Wert gespeichert: es gilt der neutrale Wert.
    Identity,
    Constant(Vec<f32>),
    /// Ein Wert pro Zeitschritt der Animation.
    Keyframes { dim: usize, controls: Vec<f32> },
    Spline { degree: usize, dim: usize, knots: Vec<f32>, controls: Vec<f32> },
}

/// Faktor und Versatz für verkleinert gespeicherte Drehungen (Bibliothek
/// 0x180093590); die Einträge 8–15 sind dieselben mit umgekehrtem Vorzeichen.
fn quaternion_range(entry: u16) -> (f32, f32) {
    const R: f32 = std::f32::consts::SQRT_2;
    const TABLE: [(f32, f32); 8] = [
        (R, -R / 2.0),
        (R / 2.0, -R / 4.0),
        (R / 4.0, -R * 3.0 / 8.0),
        (R / 4.0, -R / 8.0),
        (R / 4.0, R / 8.0),
        (R / 8.0, -R / 8.0),
        (R / 8.0, -R / 16.0),
        (R / 8.0, 0.0),
    ];
    let (scale, offset) = TABLE[(entry & 7) as usize];
    if entry & 8 != 0 { (-scale, -offset) } else { (scale, offset) }
}

/// Drei gespeicherte Werte plus die fehlende vierte Größe aus der Länge 1.
fn unpack_quaternion(raw: [u32; 3], bits: u32, ranges: &[(f32, f32); 4]) -> [f32; 4] {
    let mask = (1u32 << bits) - 1;
    let top = 1u32 << bits;
    let missing = (((raw[1] & top) >> (bits - 1)) | ((raw[2] & top) >> bits)) as usize;
    let mut q = [0f32; 4];
    let mut sum = 0.0;
    for (i, r) in raw.iter().enumerate() {
        let slot = (missing + 1 + i) & 3;
        let (scale, offset) = ranges[slot];
        q[slot] = (r & mask) as f32 * (scale / mask as f32) + offset;
        sum += q[slot] * q[slot];
    }
    let w = (1.0 - sum).max(0.0).sqrt();
    q[missing] = if raw[0] & top != 0 { -w } else { w };
    q
}

impl Curve {
    /// Liest eine Kurve aus der eingebetteten `Curve`-Struktur einer Spur.
    pub fn read(holder: &Obj, dim: usize) -> Curve {
        let Some(data) = holder.object("CurveData") else {
            return Self::read_old(holder, dim);
        };
        Self::read_data(&data).unwrap_or(Curve::Identity)
    }

    /// Frühere Dateien speichern Grad, Knoten und Werte direkt.
    fn read_old(holder: &Obj, dim: usize) -> Curve {
        let degree = holder.int("Degree").unwrap_or(0).clamp(0, 3) as usize;
        let list = |n: &str| -> Vec<f32> {
            holder.field(n).map(|f| f.number_list().iter().map(|v| *v as f32).collect()).unwrap_or_default()
        };
        Self::spline(degree, dim, list("Knots"), list("Controls"))
    }

    fn spline(degree: usize, dim: usize, knots: Vec<f32>, controls: Vec<f32>) -> Curve {
        if controls.len() < dim || dim == 0 {
            return Curve::Identity;
        }
        if knots.len() <= 1 {
            return Curve::Constant(controls[..dim].to_vec());
        }
        if controls.len() < knots.len() * dim {
            return Curve::Identity;
        }
        Curve::Spline { degree: degree.min(3), dim, knots, controls }
    }

    fn read_data(data: &Obj) -> Option<Curve> {
        let header = data.fields().next()?.objects().into_iter().next()?;
        let format = header.int("Format")?;
        let degree = header.int("Degree")?.clamp(0, 3) as usize;
        let list = |n: &str| -> Vec<f64> { data.field(n).map(|f| f.number_list()).unwrap_or_default() };
        let floats = |v: Vec<f64>| v.into_iter().map(|x| x as f32).collect::<Vec<f32>>();
        // Knotenabstand: 1 / (obere 16 Bit einer Gleitkommazahl).
        let knot_step = || {
            let top = data.int("OneOverKnotScaleTrunc").unwrap_or(0) as u32;
            1.0 / f32::from_bits(top << 16)
        };
        let knots = |raw: &[f64], step: f32| raw.iter().map(|k| *k as f32 * step).collect::<Vec<f32>>();
        let three = |n: &str| data.array::<3>(n).unwrap_or_default();
        let (scales, offsets) = (three("ControlScales"), three("ControlOffsets"));

        Some(match format {
            0 => {
                let dim = data.int("Dimension")?.max(1) as usize;
                Curve::Keyframes { dim, controls: floats(list("Controls")) }
            }
            1 => {
                let k = floats(list("Knots"));
                let c = floats(list("Controls"));
                Self::spline(degree, c.len() / k.len().max(1), k, c)
            }
            2 => Curve::Identity,
            3 => Curve::Constant(floats(list("Controls"))),
            4 | 5 => Curve::Constant(data.floats("Controls")),
            6 | 7 => {
                let so = floats(list("ControlScaleOffsets"));
                let raw = list("KnotsControls");
                let dim = so.len() / 2;
                let n = raw.len() / (dim + 1);
                let controls = raw[n..n * (dim + 1)]
                    .iter()
                    .enumerate()
                    .map(|(i, v)| *v as f32 * so[i % dim] + so[dim + i % dim])
                    .collect();
                Self::spline(degree, dim, knots(&raw[..n], knot_step()), controls)
            }
            8 | 9 => {
                let raw = list("KnotsControls");
                let n = raw.len() / 4;
                let table = data.int("ScaleOffsetTableEntries")? as u16;
                let ranges = std::array::from_fn(|i| quaternion_range(table >> (4 * i) & 15));
                let bits = if format == 8 { 15 } else { 7 };
                let controls = raw[n..n * 4]
                    .chunks_exact(3)
                    .flat_map(|c| unpack_quaternion([c[0] as u32, c[1] as u32, c[2] as u32], bits, &ranges))
                    .collect();
                Self::spline(degree, 4, knots(&raw[..n], 1.0 / data.float("OneOverKnotScale")?), controls)
            }
            10 | 11 | 13 | 15 => {
                let raw = list("KnotsControls");
                let n = raw.len() / 4;
                let value = |i: usize, v: &f64| *v as f32 * scales[i] + offsets[i];
                let k = knots(&raw[..n], knot_step());
                let triples = raw[n..n * 4].chunks_exact(3);
                if format <= 11 {
                    let c = triples.flat_map(|t| [value(0, &t[0]), value(1, &t[1]), value(2, &t[2])]).collect();
                    Self::spline(degree, 3, k, c)
                } else {
                    let c = triples
                        .flat_map(|t| {
                            let (a, b, c) = (value(0, &t[0]), value(1, &t[1]), value(2, &t[2]));
                            [a, 0.0, 0.0, 0.0, b, 0.0, 0.0, 0.0, c]
                        })
                        .collect();
                    Self::spline(degree, 9, k, c)
                }
            }
            12 | 14 => {
                let raw = list("KnotsControls");
                let n = raw.len() / 2;
                let (scale, offset) = (data.float("ControlScale")?, data.float("ControlOffset")?);
                let c = raw[n..n * 2]
                    .iter()
                    .flat_map(|v| {
                        let s = *v as f32 * scale + offset;
                        [s, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, s]
                    })
                    .collect();
                Self::spline(degree, 9, knots(&raw[..n], knot_step()), c)
            }
            16..=18 => {
                let raw = list("KnotsControls");
                let n = raw.len() / 2;
                let step = if format == 16 { 1.0 } else { knot_step() };
                let c = raw[n..n * 2]
                    .iter()
                    .flat_map(|v| std::array::from_fn::<f32, 3, _>(|i| *v as f32 * scales[i] + offsets[i]))
                    .collect();
                Self::spline(degree, 3, knots(&raw[..n], step), c)
            }
            _ => return None,
        })
    }

    pub fn is_animated(&self) -> bool {
        matches!(self, Curve::Keyframes { .. } | Curve::Spline { .. })
    }

    pub fn describe(&self) -> String {
        match self {
            Curve::Identity => "neutral".into(),
            Curve::Constant(_) => "konstant".into(),
            Curve::Keyframes { dim, controls } => format!("{} Einzelbilder", controls.len() / dim.max(&1)),
            Curve::Spline { degree, knots, .. } => format!("{} Knoten, Grad {degree}", knots.len()),
        }
    }

    /// Wert zur Zeit `t`. `out` enthält beim Aufruf den neutralen Wert.
    /// Mit `looped` wird über das Ende hinweg weich an den Anfang angeschlossen.
    pub fn sample(&self, t: f32, duration: f32, step: f32, looped: bool, out: &mut [f32]) {
        let dim = out.len();
        match self {
            Curve::Identity => {}
            Curve::Constant(v) => {
                if v.len() >= dim {
                    out.copy_from_slice(&v[..dim]);
                }
            }
            Curve::Keyframes { dim: d, controls } => {
                let frames = controls.len() / d;
                if *d == dim && frames > 0 {
                    let i = ((t / step.max(1e-6) + 0.5) as usize).min(frames - 1);
                    out.copy_from_slice(&controls[i * d..(i + 1) * d]);
                }
            }
            Curve::Spline { degree, dim: d, knots, controls } => {
                if *d == dim {
                    sample_spline(*degree, knots, controls, t, duration, looped, out);
                }
            }
        }
        if dim == 4 && self.is_animated() {
            let len = out.iter().map(|v| v * v).sum::<f32>().sqrt();
            if len > 0.0 {
                out.iter_mut().for_each(|v| *v /= len);
            }
        }
    }
}

fn sample_spline(degree: usize, knots: &[f32], controls: &[f32], t: f32, duration: f32, looped: bool, out: &mut [f32]) {
    let dim = out.len();
    let n = knots.len();
    // Erster Knoten hinter t; am Ende bleibt es beim letzten.
    let at = knots.partition_point(|&k| k <= t).min(n - 1) as isize;
    // Beim Schleifen fällt der letzte Knoten weg, er entspricht dem ersten.
    let period = (n as isize - 1).max(1);
    let last = n as isize - 1;
    let pick = |i: isize| -> (f32, usize) {
        if looped && n > 1 && (i < 0 || i > last) {
            let wrap = i.div_euclid(period);
            let j = i.rem_euclid(period) as usize;
            (knots[j] + wrap as f32 * duration, j)
        } else {
            let j = i.clamp(0, last) as usize;
            (knots[j], j)
        }
    };
    let k = |i: isize| pick(at + i).0;
    let ratio = |a: f32, b: f32| if b != a { (t - a) / (b - a) } else { 0.0 };

    let mut weights = [0f32; 4];
    match degree {
        0 => weights[0] = 1.0,
        1 => {
            let a = ratio(k(-1), k(0));
            weights[..2].copy_from_slice(&[1.0 - a, a]);
        }
        2 => {
            let a = ratio(k(-2), k(0));
            let b = ratio(k(-1), k(0));
            let c = ratio(k(-1), k(1)) * b;
            let ab = a + b - a * b;
            weights[..3].copy_from_slice(&[1.0 - ab, ab - c, c]);
        }
        _ => {
            let l0 = ratio(k(-1), k(0));
            let (m0, m1) = (ratio(k(-2), k(0)), ratio(k(-1), k(1)));
            let (h0, h1, h2) = (ratio(k(-3), k(0)), ratio(k(-2), k(1)), ratio(k(-1), k(2)));
            // Zweite Ebene: Gewichte der drei Zwischenpunkte.
            let (p, q, r) = ((1.0 - m0) * (1.0 - l0), m0 * (1.0 - l0) + (1.0 - m1) * l0, m1 * l0);
            weights = [p * (1.0 - h0), p * h0 + q * (1.0 - h1), q * h1 + r * (1.0 - h2), r * h2];
        }
    }

    let mut result = [0f32; 9];
    let mut previous: Option<[f32; 4]> = None;
    for (i, w) in weights[..=degree].iter().enumerate() {
        let j = pick(at + i as isize - degree as isize).1;
        let c = &controls[j * dim..(j + 1) * dim];
        let mut sign = 1.0;
        if dim == 4 {
            // Benachbarte Drehungen in dieselbe Halbkugel legen.
            if let Some(p) = previous {
                if c.iter().zip(p).map(|(a, b)| a * b).sum::<f32>() < 0.0 {
                    sign = -1.0;
                }
            }
            previous = Some(std::array::from_fn(|x| c[x] * sign));
        }
        for (r, v) in result.iter_mut().zip(c) {
            *r += v * sign * w;
        }
    }
    out.copy_from_slice(&result[..dim]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_and_quadratic() {
        let line = Curve::spline(1, 3, vec![0.0, 1.0, 2.0], vec![0., 0., 0., 2., 4., 6., 4., 8., 12.]);
        let mut v = [9.0; 3];
        line.sample(0.5, 2.0, 0.1, false, &mut v);
        assert_eq!(v, [1.0, 2.0, 3.0]);
        line.sample(2.0, 2.0, 0.1, false, &mut v);
        assert_eq!(v, [4.0, 8.0, 12.0]);
        // Gleiche Kontrollwerte ergeben bei jedem Grad denselben Wert.
        for degree in 0..4 {
            let c = Curve::spline(degree, 3, vec![0.0, 0.5, 1.0, 1.5], [1., 2., 3.].repeat(4));
            for i in 0..=15 {
                let mut v = [0.0; 3];
                c.sample(i as f32 * 0.1, 1.5, 0.1, i % 2 == 0, &mut v);
                assert!((v[2] - 3.0).abs() < 1e-5, "Grad {degree}: {v:?}");
            }
        }
    }

    #[test]
    fn quaternions_have_unit_length() {
        let ranges = std::array::from_fn(|_| quaternion_range(0));
        let q = unpack_quaternion([0x4000, 0xc000, 0x3fff], 15, &ranges);
        assert!((q.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-5);
        assert!(q[2] > 0.99, "fehlende Komponente ist Nummer 2: {q:?}");
    }
}
