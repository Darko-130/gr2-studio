//! Eigener Fensterrahmen: Titelleiste, Fensterknöpfe, Ränder zum Ziehen.

use super::{View, Studio, look, menu};
use egui::{CursorIcon, Rect, ResizeDirection, RichText, Sense, Stroke, Ui, ViewportCommand, pos2, vec2};
use look::WindowButton;

/// macOS behält seine gewohnte Titelleiste, dort lässt sich der Rand nicht selbst ziehen.
pub const OWN: bool = !cfg!(target_os = "macos");
/// Runde Ecken brauchen ein durchsichtiges Fenster.
pub const ROUND: bool = cfg!(target_os = "linux");
pub const HEIGHT: f32 = 44.0;

fn filled(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized == Some(true) || i.viewport().fullscreen == Some(true))
}

/// Eckenradius des Fensters; maximiert ist es eckig.
pub fn corner(ctx: &egui::Context) -> u8 {
    if ROUND && !filled(ctx) { 10 } else { 0 }
}

pub fn logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let icon = eframe::icon_data::from_png_bytes(menu::PNG).ok()?;
    let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
    Some(ctx.load_texture("logo", image, options))
}

impl Studio {
    pub fn title_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let bar = ui.max_rect();
        // Zuerst die freie Fläche, damit die Knöpfe darüber liegen.
        let empty = ui.interact(bar, ui.scope_id().with("ziehen"), Sense::click_and_drag());
        let large = filled(&ctx);
        if OWN && empty.double_clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Maximized(!large));
        } else if OWN && empty.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }

        let tabs = Rect::from_center_size(bar.center(), vec2(300.0, 30.0));
        let left = Rect::from_min_max(bar.min + vec2(12.0, 0.0), pos2(tabs.left() - 12.0, bar.bottom()));
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.horizontal_centered(|ui| {
                if let Some(t) = &self.logo {
                    ui.add(egui::Image::new((t.id(), vec2(22.0, 22.0))));
                }
                ui.label(RichText::new("GR2 Studio").size(13.5));
                if let Some(d) = self.save_doc() {
                    let more = self.docs.len() - 1;
                    let text = if more > 0 { format!("{} + {more}", d.title) } else { d.title.clone() };
                    ui.add(egui::Label::new(RichText::new(text).color(look::DIM)).truncate());
                }
            });
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(tabs), |ui| {
            let views = [(View::Scene, "3D-Ansicht"), (View::Textures, "Texturen"), (View::Data, "Alle Daten")];
            let fields = look::segments(ui, tabs.size(), &views.map(|(v, name)| (name, self.view == v)));
            for (r, (view, _)) in fields.iter().zip(views) {
                if r.clicked() {
                    self.view = view;
                }
            }
        });
        if OWN {
            let right = Rect::from_min_max(pos2(bar.right() - 110.0, bar.top() + 6.0), bar.max - vec2(7.0, 6.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let size = if large { WindowButton::Restore } else { WindowButton::Maximize };
                    if look::window_button(ui, WindowButton::Minimize).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
                    }
                    if look::window_button(ui, size).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Maximized(!large));
                    }
                    if look::window_button(ui, WindowButton::Close).clicked() {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                });
            });
        }
        ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, look::EDGE));
    }
}

/// Zeichnet die Fensterkante und macht sie zum Ändern der Größe greifbar.
pub fn border(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if !OWN || filled(&ctx) {
        return;
    }
    let w = ctx.content_rect();
    let round = corner(&ctx);
    ui.painter().rect_stroke(w, round, Stroke::new(1.0, egui::Color32::from_rgb(0x45, 0x49, 0x54)), egui::StrokeKind::Inside);
    let (e, c) = (5.0, 12.0);
    let area = |x0, y0, x1, y1| Rect::from_min_max(pos2(x0, y0), pos2(x1, y1));
    use ResizeDirection::*;
    // Ecken zuletzt, sie liegen über den Kanten.
    for (i, (r, direction, cursor)) in [
        (area(w.left(), w.top(), w.right(), w.top() + e), North, CursorIcon::ResizeNorth),
        (area(w.left(), w.bottom() - e, w.right(), w.bottom()), South, CursorIcon::ResizeSouth),
        (area(w.left(), w.top(), w.left() + e, w.bottom()), West, CursorIcon::ResizeWest),
        (area(w.right() - e, w.top(), w.right(), w.bottom()), East, CursorIcon::ResizeEast),
        (area(w.left(), w.top(), w.left() + c, w.top() + c), NorthWest, CursorIcon::ResizeNorthWest),
        (area(w.right() - c, w.top(), w.right(), w.top() + c), NorthEast, CursorIcon::ResizeNorthEast),
        (area(w.left(), w.bottom() - c, w.left() + c, w.bottom()), SouthWest, CursorIcon::ResizeSouthWest),
        (area(w.right() - c, w.bottom() - c, w.right(), w.bottom()), SouthEast, CursorIcon::ResizeSouthEast),
    ]
    .into_iter()
    .enumerate()
    {
        let r = ui.interact(r, ui.scope_id().with(("rand", i)), Sense::drag()).on_hover_cursor(cursor);
        if r.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
        }
    }
}
