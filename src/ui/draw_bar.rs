//! The Roads tool's bar over the view: the ways to draw a road, and what the next click is for;
//! and the measures of the road being drawn, beside the cursor.

use super::easy::pill;
use super::*;
use crate::editor::draw_modes::DrawMode;
use crate::editor::road_brush::Change;

/// The Free button (`name`: with its name even while it is off).
pub(super) fn free_button(ui: &mut egui::Ui, ed: &mut Editor, name: bool) {
    let on = ed.is_free();
    let text = trc("building without snapping", "Free");
    let r = pill(ui, Some(Icon::LinkOff), if name || on { text } else { "" }, on, 28.0);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, text));
    if r.on_hover_text(format!("{text}\n{}", free_help())).clicked() {
        ed.toggle_free();
    }
}

pub(crate) fn free_help() -> &'static str {
    tr("Build without any snapping: the grid, the angle step, road ends and junctions, surfaces and the nearest road all let go at once. Press again and they are as they were")
}

/// What the brush does, while it is on.
pub(super) fn brush_changes(ui: &mut egui::Ui, ed: &mut Editor) {
    ui.horizontal(|ui| {
        let c = &mut ed.road_brush.change;
        ui.selectable_value(c, Change::Type, tr("Change the type")).on_hover_text(tr("To the road type chosen in the catalogue"));
        ui.selectable_value(c, Change::Cover, tr("Cover the sides")).on_hover_text(crate::ui_edit::cover_help());
        ui.selectable_value(c, Change::Uncover, tr("Take the cover off"));
    });
}

/// The brush's tick in the Roads panel: it gives way when another of the tool's tools is ticked.
pub(super) fn brush_option(ui: &mut egui::Ui, ed: &mut Editor) {
    let others = |ed: &Editor| ed.bus_pocket || ed.fork_tool || ed.roundabout || ed.multi.on || ed.insert_crossing.on;
    let mut on = ed.road_brush.on;
    if check(ui, &mut on, icons::labelled(Icon::Brush, tr("Change roads with a brush"))).on_hover_text(brush_help()).changed() {
        ed.set_road_brush(on);
    } else if on && others(ed) && !ed.road_brush.others_were {
        ed.road_brush.on = false;
    }
    ed.road_brush.others_were = others(ed);
    if ed.road_brush.on {
        brush_changes(ui, ed);
    }
}

fn brush_help() -> &'static str {
    tr("Click a road to change that piece, or drag along it to change only the stretch you go over. The rest of the road stays as it is, and one undo takes a stroke back")
}

/// The ways to draw as a row of buttons (`names`: with their names, else the icon alone with the
/// name under the mouse; `grid`: the blocks among them).
pub(super) fn modes(ui: &mut egui::Ui, ed: &mut Editor, grid: bool, names: bool) {
    let now = ed.draw_mode();
    Frame::new().fill(pal().field).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for m in DrawMode::ALL.into_iter().filter(|m| grid || *m != DrawMode::Grid) {
                let name = if names || now == Some(m) { m.label() } else { "" };
                let r = pill(ui, Some(m.icon()), name, now == Some(m), 28.0);
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, now == Some(m), m.label()));
                if r.on_hover_text(format!("{}\n{}", m.label(), m.help())).clicked() && now != Some(m) {
                    ed.set_draw_mode(m);
                }
            }
        });
    });
}

/// The bar at the top of the view while the Roads tool is at hand (the Easy mode has it in its
/// tray).
pub fn show(ctx: &egui::Context, ed: &mut Editor, view: egui::Rect) {
    if ed.tool != Tool::Roads || ed.doc.is_none() || !view.is_positive() {
        return;
    }
    egui::Area::new(Id::new("draw modes")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_TOP).fixed_pos(egui::pos2(view.center().x, view.top() + 10.0)).show(ctx, |ui| {
        Frame::new().fill(pal().overlay).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(4)).stroke(Stroke::new(1.0, pal().border)).show(ui, |ui| {
            ui.vertical(|ui| {
                let wide = view.width() > 900.0;
                ui.horizontal(|ui| {
                    modes(ui, ed, true, wide);
                    let on = ed.road_brush.on;
                    let name = tr("Change roads");
                    let r = pill(ui, Some(Icon::Brush), if wide || on { name } else { "" }, on, 28.0);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, name));
                    if r.on_hover_text(format!("{name}\n{}", brush_help())).clicked() {
                        ed.set_road_brush(!on);
                    }
                    free_button(ui, ed, wide);
                });
                if ed.road_brush.on {
                    brush_changes(ui, ed);
                }
                if let Some(h) = ed.draw_hint() {
                    ui.label(RichText::new(h).small().color(pal().text_strong));
                }
            });
        });
    });
}

/// Length, bend, angle and climb of the road being drawn, under its end; red, with the reason,
/// where a bus could not go.
pub fn paint_measures(ctx: &egui::Context, ed: &Editor, cam: &crate::camera::Camera, view: egui::Rect) {
    let Some(m) = ed.measures() else { return };
    let Some((x, y)) = crate::selection::project(cam, m.end, view.width(), view.height()) else { return };
    let problem = m.problem();
    let text = match problem {
        Some(p) => format!("{}\n{p}", m.text()),
        None => m.text(),
    };
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, Id::new("road measures"))).with_clip_rect(view);
    let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.5), Color32::WHITE);
    let r = egui::Rect::from_min_size(view.min + Vec2::new(x + 18.0, y + 18.0), galley.size() + Vec2::new(12.0, 6.0));
    painter.rect_filled(r, CornerRadius::same(4), if problem.is_some() { Color32::from_rgb(200, 55, 45) } else { Color32::from_black_alpha(190) });
    painter.galley(r.min + Vec2::new(6.0, 3.0), galley, Color32::WHITE);
}
