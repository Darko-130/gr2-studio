//! Farben und Bedienelemente des Fensters.

use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// Verlauf hinter dem Modell, oben und unten.
pub const VIEW: [Color32; 2] = [Color32::from_rgb(0x50, 0x55, 0x60), Color32::from_rgb(0x2c, 0x2f, 0x36)];
pub const BAR: Color32 = Color32::from_rgb(0x1c, 0x1e, 0x23);
pub const PANE: Color32 = Color32::from_rgb(0x23, 0x25, 0x2b);
pub const EDGE: Color32 = Color32::from_rgb(0x35, 0x38, 0x41);
pub const TEXT: Color32 = Color32::from_rgb(0xe6, 0xe8, 0xec);
pub const DIM: Color32 = Color32::from_rgb(0x9a, 0xa0, 0xac);
/// Die eine Akzentfarbe: alles Aktive und die wichtigste Handlung.
pub const ACCENT: Color32 = Color32::from_rgb(0x3b, 0x7d, 0xd8);
/// Ausgewählte Knochen in der 3D-Ansicht.
pub const PICK: Color32 = Color32::from_rgb(0xf0, 0x97, 0x2f);
pub const WARN: Color32 = Color32::from_rgb(0xf2, 0xc1, 0x4e);
const CLOSE: Color32 = Color32::from_rgb(0xd9, 0x4b, 0x45);
const FIELD: Color32 = Color32::from_rgb(0x2e, 0x31, 0x39);
const HOT: Color32 = Color32::from_rgb(0x39, 0x3d, 0x47);

pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.global_style_mut(|s| {
        let v = &mut s.visuals;
        v.panel_fill = PANE;
        v.window_fill = PANE;
        v.window_stroke = Stroke::new(1.0, EDGE);
        v.window_corner_radius = CornerRadius::same(10);
        v.extreme_bg_color = Color32::from_rgb(0x17, 0x18, 0x1c);
        v.faint_bg_color = Color32::from_rgb(0x28, 0x2a, 0x31);
        v.override_text_color = Some(TEXT);
        v.selection.bg_fill = ACCENT;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = Color32::from_rgb(0x82, 0xb4, 0xf5);
        for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
            w.corner_radius = CornerRadius::same(5);
        }
        v.widgets.open.weak_bg_fill = BAR;
        v.widgets.inactive.weak_bg_fill = FIELD;
        v.widgets.inactive.bg_fill = Color32::from_rgb(0x3d, 0x41, 0x4b);
        v.widgets.hovered.weak_bg_fill = HOT;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(0x55, 0x5a, 0x67));
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, EDGE);
        s.spacing.item_spacing = vec2(8.0, 5.0);
        s.spacing.window_margin = egui::Margin::same(16);
        s.text_styles.insert(egui::TextStyle::Heading, FontId::proportional(15.0));
        s.spacing.button_padding = vec2(10.0, 5.0);
        s.interaction.selectable_labels = false;
    });
}

// ---- Symbole ---------------------------------------------------------------------

#[derive(Clone, Copy)]
pub enum Icon {
    Open,
    Add,
    Save,
    Picture,
    Figure,
    Export,
    Plugin,
    Package,
    Fit,
    Menu,
}

/// Strichsymbol in einem Feld von 16 × 16 Punkten.
fn icon(p: &Painter, center: Pos2, which: Icon, color: Color32) {
    let stroke = Stroke::new(1.3, color);
    let at = |(x, y): (f32, f32)| center + vec2(x - 8.0, y - 8.0);
    let line = |points: &[(f32, f32)]| {
        p.line(points.iter().copied().map(at).collect(), stroke);
    };
    let frame = |x0, y0, x1, y1| {
        p.rect_stroke(Rect::from_min_max(at((x0, y0)), at((x1, y1))), 1, stroke, StrokeKind::Middle);
    };
    match which {
        Icon::Open => line(&[(2., 13.), (2., 3.), (6., 3.), (7.5, 5.), (13., 5.), (13., 7.5), (4.5, 7.5), (2., 13.), (12., 13.), (14.5, 7.5), (13., 7.5)]),
        Icon::Add => {
            frame(2., 2., 14., 14.);
            line(&[(8., 5.), (8., 11.)]);
            line(&[(5., 8.), (11., 8.)]);
        }
        Icon::Save => {
            line(&[(2., 2.), (11., 2.), (14., 5.), (14., 14.), (2., 14.), (2., 2.)]);
            line(&[(5., 2.), (5., 5.5), (10., 5.5), (10., 2.)]);
            line(&[(4.5, 14.), (4.5, 9.), (11.5, 9.), (11.5, 14.)]);
        }
        Icon::Picture => {
            frame(2., 3., 14., 13.);
            p.circle_stroke(at((5.5, 6.3)), 1.2, stroke);
            line(&[(2., 12.), (6.5, 8.8), (8.5, 10.5), (11., 7.5), (14., 10.5)]);
        }
        Icon::Figure => {
            p.circle_stroke(at((8., 4.3)), 2.5, stroke);
            line(&[(3., 14.), (3., 11.5), (5., 9.3), (11., 9.3), (13., 11.5), (13., 14.)]);
        }
        Icon::Export => {
            line(&[(6., 3.), (2., 3.), (2., 14.), (13., 14.), (13., 10.)]);
            line(&[(6., 10.), (14., 2.)]);
            line(&[(9., 2.), (14., 2.), (14., 7.)]);
        }
        Icon::Plugin => {
            frame(4., 5.5, 12., 10.5);
            line(&[(6., 5.5), (6., 2.)]);
            line(&[(10., 5.5), (10., 2.)]);
            line(&[(8., 10.5), (8., 14.5)]);
        }
        Icon::Package => {
            line(&[(8., 1.5), (14., 4.7), (14., 11.3), (8., 14.5), (2., 11.3), (2., 4.7), (8., 1.5)]);
            line(&[(2., 4.7), (8., 8.), (14., 4.7)]);
            line(&[(8., 8.), (8., 14.5)]);
        }
        Icon::Fit => {
            line(&[(2., 5.5), (2., 2.), (5.5, 2.)]);
            line(&[(10.5, 2.), (14., 2.), (14., 5.5)]);
            line(&[(14., 10.5), (14., 14.), (10.5, 14.)]);
            line(&[(5.5, 14.), (2., 14.), (2., 10.5)]);
            p.circle_filled(at((8., 8.)), 1.6, color);
        }
        Icon::Menu => {
            for (x, y) in [(2., 2.), (9., 2.), (2., 9.), (9., 9.)] {
                p.rect_stroke(Rect::from_min_size(at((x, y)), vec2(5.0, 5.0)), 0, stroke, StrokeKind::Middle);
            }
        }
    }
}

// ---- Fensterknöpfe ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub enum WindowButton {
    Minimize,
    Maximize,
    Restore,
    Close,
}

/// Runder Knopf der Titelleiste. Das Symbol ist immer zu sehen.
pub fn window_button(ui: &mut Ui, which: WindowButton) -> Response {
    // Die Klickfläche ist größer als der Kreis.
    let (rect, response) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    let name = match which {
        WindowButton::Minimize => "Minimieren",
        WindowButton::Maximize => "Maximieren",
        WindowButton::Restore => "Verkleinern",
        WindowButton::Close => "Schließen",
    };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let hot = response.hovered() || response.has_focus();
    let hover = if which == WindowButton::Close { CLOSE } else { Color32::from_rgb(0x4a, 0x4f, 0x5b) };
    let fill = if response.is_pointer_button_down_on() { hover.gamma_multiply(0.75) } else if hot { hover } else { FIELD };
    let (p, c) = (ui.painter(), rect.center());
    p.circle_filled(c, 12.0, fill);
    let stroke = Stroke::new(1.4, if hot { Color32::WHITE } else { Color32::from_rgb(0xc4, 0xc8, 0xd0) });
    let r = 3.8;
    match which {
        WindowButton::Minimize => {
            p.line_segment([c + vec2(-r, 0.0), c + vec2(r, 0.0)], stroke);
        }
        WindowButton::Maximize => {
            p.rect_stroke(Rect::from_center_size(c, vec2(r, r) * 2.0), 0, stroke, StrokeKind::Middle);
        }
        WindowButton::Restore => {
            let front = Rect::from_min_max(c + vec2(-r - 0.5, -r + 2.0), c + vec2(r - 2.0, r + 0.5));
            p.rect_stroke(front, 0, stroke, StrokeKind::Middle);
            let back = [(-r + 2.0, -r - 0.5), (r + 0.5, -r - 0.5), (r + 0.5, r - 2.0)];
            p.line(back.iter().map(|&(x, y)| c + vec2(x, y)).collect(), stroke);
        }
        WindowButton::Close => {
            p.line_segment([c + vec2(-r, -r), c + vec2(r, r)], stroke);
            p.line_segment([c + vec2(-r, r), c + vec2(r, -r)], stroke);
        }
    }
    response.on_hover_text(name)
}

// ---- Bedienelemente --------------------------------------------------------------

/// Überschrift eines Abschnitts der rechten Leiste.
pub fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(9.0);
    ui.label(egui::RichText::new(text).size(11.5).color(DIM));
    ui.add_space(1.0);
}

/// Dünne Trennlinie zwischen zwei Abschnitten.
pub fn divider(ui: &mut Ui) {
    ui.add_space(6.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, Stroke::new(1.0, EDGE));
}

fn button(ui: &mut Ui, which: Icon, text: &str, enabled: bool, primary: bool) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let height = if primary { 32.0 } else { 27.0 };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), height), sense);
    let label = text.to_owned();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
    let hot = enabled && (response.hovered() || response.has_focus());
    let fill = match (primary, hot) {
        (true, false) => ACCENT,
        (true, true) => Color32::from_rgb(0x4d, 0x8e, 0xe6),
        (false, true) => HOT,
        (false, false) => Color32::TRANSPARENT,
    };
    let fade = if enabled { 1.0 } else { 0.4 };
    let p = ui.painter();
    p.rect_filled(rect, 6, fill.gamma_multiply(fade));
    let (ink, sign) = if primary { (Color32::WHITE, Color32::WHITE) } else { (TEXT, if hot { TEXT } else { DIM }) };
    icon(p, rect.left_center() + vec2(18.0, 0.0), which, sign.gamma_multiply(fade));
    p.text(rect.left_center() + vec2(36.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(13.0), ink.gamma_multiply(fade));
    response
}

pub fn action(ui: &mut Ui, which: Icon, text: &str, enabled: bool) -> Response {
    button(ui, which, text, enabled, false)
}

/// Die wichtigste Handlung, farbig gefüllt.
pub fn primary(ui: &mut Ui, which: Icon, text: &str) -> Response {
    button(ui, which, text, true, true)
}

/// Zeile mit Schiebeschalter.
pub fn toggle(ui: &mut Ui, text: &str, on: &mut bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    if response.clicked() {
        *on = !*on;
    }
    let (label, state) = (text.to_owned(), *on);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, state, &label));
    let t = ui.ctx().animate_bool_with_time(response.id, *on, 0.12);
    let hot = response.hovered() || response.has_focus();
    let p = ui.painter();
    if hot {
        p.rect_filled(rect, 6, HOT);
    }
    p.text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, text, FontId::proportional(13.0), TEXT);
    let track = Rect::from_center_size(rect.right_center() - vec2(24.0, 0.0), vec2(28.0, 16.0));
    p.rect_filled(track, 8, Color32::from_rgb(0x4a, 0x4e, 0x59).lerp_to_gamma(ACCENT, t));
    let knob = pos2(egui::lerp(track.left() + 8.0..=track.right() - 8.0, t), track.center().y);
    p.circle_filled(knob, 5.5, Color32::from_rgb(0xc4, 0xc8, 0xd0).lerp_to_gamma(Color32::WHITE, t));
    response
}

/// Zusammenhängende Auswahl, von der genau ein Feld aktiv ist.
pub fn segments(ui: &mut Ui, size: egui::Vec2, items: &[(&str, bool)]) -> Vec<Response> {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 7, Color32::from_rgb(0x15, 0x16, 0x1a));
    // Jedes Feld bekommt seine Textbreite und den gleichen Anteil am Rest.
    let font = FontId::proportional(12.5);
    let measure = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), font.clone(), TEXT).size().x;
    let widths: Vec<f32> = items.iter().map(|i| measure(i.0)).collect();
    let spare = (size.x - 4.0 - widths.iter().sum::<f32>()) / items.len() as f32;
    let mut min = rect.min + vec2(2.0, 2.0);
    let mut out = Vec::new();
    for (&(text, active), width) in items.iter().zip(widths) {
        let cell = Rect::from_min_size(min, vec2(width + spare, size.y - 4.0));
        min.x = cell.right();
        let response = ui.interact(cell, ui.scope_id().with(("segment", text)), Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, text));
        let hot = response.hovered() || response.has_focus();
        if active || hot {
            ui.painter().rect_filled(cell, 5, if active { Color32::from_rgb(0x3e, 0x43, 0x4f) } else { FIELD });
        }
        let ink = if active || hot { TEXT } else { DIM };
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, text, font.clone(), ink);
        out.push(response);
    }
    out
}

/// Reiter mit Linie darunter und optionaler Anzahl.
pub fn tab(ui: &mut Ui, text: &str, count: Option<usize>, active: bool) -> Response {
    let ink = |on| if on { TEXT } else { DIM };
    let title = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(13.0), Color32::PLACEHOLDER);
    let badge = count.map(|n| ui.painter().layout_no_wrap(number(n), FontId::proportional(11.0), DIM));
    let extra = badge.as_ref().map_or(0.0, |b| b.size().x + 18.0);
    let (rect, response) = ui.allocate_exact_size(vec2(title.size().x + extra + 24.0, TAB_HEIGHT), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, text));
    let p = ui.painter();
    let y = rect.center().y;
    let start = rect.left() + 12.0;
    let end = start + title.size().x;
    p.galley(pos2(start, y - title.size().y / 2.0), title, ink(active || response.hovered()));
    if let Some(b) = badge {
        let pill = Rect::from_min_size(pos2(end + 6.0, y - 8.0), vec2(b.size().x + 12.0, 16.0));
        p.rect_filled(pill, 8, FIELD);
        p.galley(pill.center() - b.size() / 2.0, b, DIM);
    }
    if active {
        let line = Rect::from_min_max(pos2(rect.left() + 10.0, rect.bottom() - 2.0), pos2(rect.right() - 10.0, rect.bottom()));
        p.rect_filled(line, 1, ACCENT);
    }
    response
}

pub const TAB_HEIGHT: f32 = 34.0;

/// Senkrechter Farbverlauf.
pub fn gradient(p: &Painter, rect: Rect, [top, bottom]: [Color32; 2]) {
    let mut mesh = egui::Mesh::default();
    for (at, color) in [(rect.left_top(), top), (rect.right_top(), top), (rect.left_bottom(), bottom), (rect.right_bottom(), bottom)] {
        mesh.colored_vertex(at, color);
    }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    p.add(mesh);
}

/// Dreieck zum Abspielen oder zwei Balken zum Anhalten.
pub fn play_icon(ui: &Ui, center: egui::Pos2, r: f32, playing: bool, color: Color32) {
    let p = ui.painter();
    if playing {
        for x in [-0.45, 0.45] {
            p.rect_filled(Rect::from_center_size(center + vec2(x * r, 0.0), vec2(r * 0.5, r * 1.7)), 1, color);
        }
    } else {
        let points = vec![center + vec2(-0.6 * r, -0.9 * r), center + vec2(0.95 * r, 0.0), center + vec2(-0.6 * r, 0.9 * r)];
        p.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    }
}

/// Große Zahlen mit Tausenderpunkten.
pub fn number(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// „1 Netz“, „2 Netze“.
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", number(n), if n == 1 { one } else { many })
}

/// Kommazahl in deutscher Schreibweise.
pub fn decimal(v: f64, places: usize) -> String {
    format!("{v:.places$}").replace('.', ",")
}

#[cfg(test)]
mod tests {
    #[test]
    fn german_numbers() {
        assert_eq!(super::number(1_234_567), "1.234.567");
        assert_eq!(super::number(999), "999");
        assert_eq!(super::decimal(1.25, 2), "1,25");
    }
}
