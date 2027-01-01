//! Detailansicht: jede Struktur der Datei mit Feldern, Typen und Werten,
//! Verweise sind anklickbar.

use super::look;
use gr2_core::gr2::container::{Field, GrFile, Kind, Loc, Obj, Type};
use std::rc::Rc;

#[derive(Clone)]
enum Place {
    One(Rc<Type>, Loc),
    /// Liste gleichartiger Einträge an bekannten Stellen.
    Many(Rc<Type>, Vec<Loc>),
}

#[derive(Clone)]
struct Step {
    name: String,
    place: Place,
}

#[derive(Default)]
pub struct DataView {
    path: Vec<Step>,
    pub doc: usize,
}

struct Row {
    index: usize,
    kind: String,
    name: String,
    value: String,
    open: Option<Step>,
}

fn number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e12 {
        return format!("{v:.0}");
    }
    let s = if v.abs() >= 0.001 && v.abs() < 1e7 { format!("{v:.5}") } else { return format!("{v:.4e}").replace('.', ",") };
    s.trim_end_matches('0').trim_end_matches('.').replace('.', ",")
}

fn numbers(list: &[f64]) -> String {
    let shown: Vec<String> = list.iter().take(16).map(|v| number(*v)).collect();
    format!("{}{}", shown.join("   "), if list.len() > 16 { " …" } else { "" })
}

/// Name eines Eintrags, falls er einen hat – hilft in Listen.
fn title(o: &Obj) -> String {
    for key in ["Name", "BoneName", "FromFileName", "Usage", "String", "ScalarName"] {
        let t = o.text(key);
        if !t.is_empty() {
            return t;
        }
    }
    o.object("Material").or_else(|| o.object("Mesh")).map(|x| x.text("Name")).unwrap_or_default()
}

fn field_row(index: usize, f: &Field) -> Row {
    let m = &f.member;
    let width = if m.width > 1 { format!(" × {}", m.width) } else { String::new() };
    let mut open = None;
    let value = match m.kind {
        Kind::String => f.text().map_or("–".into(), |t| format!("„{t}“")),
        Kind::Inline | Kind::Reference | Kind::Variant => match f.objects().first() {
            Some(o) if o.ty.members.is_empty() => "leer".into(),
            Some(o) => {
                open = Some(Place::One(o.ty.clone(), o.at));
                let t = title(o);
                if t.is_empty() { look::count(o.ty.members.len(), "Feld", "Felder") } else { t }
            }
            None => "–".into(),
        },
        Kind::ReferenceToArray | Kind::ArrayOfReferences | Kind::ReferenceToVariantArray => {
            let n = f.count();
            let ty = f.target_type();
            match (n, ty) {
                (0, _) => "leer".into(),
                (_, Some(ty)) => {
                    let places = f.objects().iter().map(|o| o.at).collect();
                    open = Some(Place::Many(ty, places));
                    look::count(n, "Eintrag", "Einträge")
                }
                _ => look::count(n, "Eintrag", "Einträge"),
            }
        }
        Kind::Transform => {
            let v = f.numbers();
            let part = |a: usize, b: usize| numbers(v.get(a..b).unwrap_or(&[]));
            format!("Position {}   |   Drehung {}", part(1, 4), part(4, 8))
        }
        _ => numbers(&f.numbers()),
    };
    let open = open.map(|place| Step { name: m.name.clone(), place });
    Row { index, kind: format!("{}{width}", m.kind.label()), name: m.name.clone(), value, open }
}

fn entry_row(file: &GrFile, index: usize, ty: &Rc<Type>, at: Loc) -> Row {
    let o = Obj { file, ty: ty.clone(), at };
    // Listen einfacher Zahlen direkt zeigen, alles andere zum Hineinklicken.
    if let [m] = &ty.members[..] {
        if m.kind.number_size().is_some() || m.kind == Kind::String {
            let f = o.fields().next().unwrap();
            return Row { index, ..field_row(index, &f) };
        }
    }
    let mut value = title(&o);
    if value.is_empty() {
        let first: Vec<String> = o
            .fields()
            .filter(|f| f.member.kind.number_size().is_some())
            .take(3)
            .map(|f| format!("{} {}", f.member.name, numbers(&f.numbers())))
            .collect();
        value = first.join("   |   ");
    }
    let place = Place::One(ty.clone(), at);
    Row { index, kind: "Eintrag".into(), name: format!("[{index}]"), value, open: Some(Step { name: format!("[{index}]"), place }) }
}

impl DataView {
    pub fn reset(&mut self, doc: usize) {
        *self = Self { path: Vec::new(), doc };
    }

    /// Öffnet die Ansicht direkt bei einem Eintrag, z. B. „Meshes“ Nummer 2.
    pub fn jump(&mut self, file: &GrFile, doc: usize, list: &str, index: usize) {
        self.reset(doc);
        self.ensure_root(file);
        let Ok(root) = file.root() else { return };
        let Some(f) = root.field(list) else { return };
        for step in [field_row(0, &f).open, f.objects().get(index).map(|o| entry_row(file, index, &o.ty, o.at)).and_then(|r| r.open)] {
            self.path.extend(step);
        }
    }

    fn ensure_root(&mut self, file: &GrFile) {
        if self.path.is_empty() {
            if let Ok(o) = file.root() {
                self.path.push(Step { name: "Datei".into(), place: Place::One(o.ty.clone(), o.at) });
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, file: &GrFile) {
        self.ensure_root(file);
        let mut keep = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (i, step) in self.path.iter().enumerate() {
                if i > 0 {
                    ui.label(egui::RichText::new("›").color(look::DIM));
                }
                if i + 1 == self.path.len() {
                    ui.strong(&step.name);
                } else if ui.link(&step.name).clicked() {
                    keep = Some(i + 1);
                }
            }
        });
        if let Some(n) = keep {
            self.path.truncate(n);
        }
        ui.separator();

        let Some(step) = self.path.last().cloned() else { return };
        let count = match &step.place {
            Place::One(ty, _) => ty.members.len(),
            Place::Many(_, all) => all.len(),
        };
        let height = 24.0;
        let full = ui.available_width();
        let columns = [0.0, 52.0, 52.0 + full * 0.17, 52.0 + full * 0.44];
        let paint = |ui: &egui::Ui, rect: egui::Rect, texts: [&str; 4], colors: [egui::Color32; 4]| {
            for (i, text) in texts.iter().enumerate() {
                let end = columns.get(i + 1).copied().unwrap_or(full);
                let cell = egui::Rect::from_min_max(
                    egui::pos2(rect.left() + columns[i] + 6.0, rect.top()),
                    egui::pos2(rect.left() + end, rect.bottom()),
                );
                let short: String = text.chars().take(400).collect();
                ui.painter().with_clip_rect(cell.intersect(ui.clip_rect())).text(
                    cell.left_center(),
                    egui::Align2::LEFT_CENTER,
                    short,
                    egui::FontId::proportional(13.0),
                    colors[i],
                );
            }
        };
        let (head, _) = ui.allocate_exact_size(egui::vec2(full, height), egui::Sense::hover());
        paint(ui, head, ["Nr.", "Art", "Name", "Wert"], [look::DIM; 4]);

        let mut next = None;
        egui::ScrollArea::vertical().id_salt(self.path.len()).auto_shrink(false).show_rows(ui, height, count, |ui, rows| {
            for i in rows {
                let row = match &step.place {
                    Place::One(ty, at) => {
                        let o = Obj { file, ty: ty.clone(), at: *at };
                        let f = o.fields().nth(i).unwrap();
                        field_row(i, &f)
                    }
                    Place::Many(ty, all) => entry_row(file, i, ty, all[i]),
                };
                let sense = if row.open.is_some() { egui::Sense::click() } else { egui::Sense::hover() };
                let (rect, response) = ui.allocate_exact_size(egui::vec2(full, height), sense);
                if response.hovered() && row.open.is_some() {
                    ui.painter().rect_filled(rect, 2, ui.visuals().widgets.hovered.weak_bg_fill);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                } else if i % 2 == 0 {
                    ui.painter().rect_filled(rect, 0, ui.visuals().faint_bg_color);
                }
                let link = if row.open.is_some() { ui.visuals().hyperlink_color } else { look::TEXT };
                let index = row.index.to_string();
                paint(ui, rect, [&index, &row.kind, &row.name, &row.value], [look::DIM, look::DIM, look::TEXT, link]);
                if response.clicked() {
                    next = row.open;
                }
            }
        });
        // In Strukturen gemeinsam genutzte Einträge können im Kreis führen;
        // der Pfad bleibt trotzdem kurz.
        if let Some(step) = next.filter(|_| self.path.len() < 24) {
            self.path.push(step);
        }
    }
}
