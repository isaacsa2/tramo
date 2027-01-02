//! The Roads tool's bar over the view: the ways to draw a road, and what the next click is for;
//! and the measures of the road being drawn, beside the cursor.

use super::easy::pill;
use super::*;
use crate::editor::draw_modes::DrawMode;
use crate::editor::line_tool::{usual_word, Colour, What};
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

fn lines_name() -> &'static str {
    tr("Paint lines")
}

fn lines_help() -> &'static str {
    tr("Paint the road itself: lines along the lanes' edges and through junctions, stop lines, zebra crossings, hatching, arrows and words. Click where a line starts and where it ends; it follows the road between")
}

/// What the Lines tool paints and how, while it is on.
pub(super) fn line_options(ui: &mut egui::Ui, ed: &mut Editor) {
    let now = |t: &crate::editor::line_tool::LineTool| (t.what, t.colour, [t.width, t.stop, t.depth, t.hatch, t.dash, t.gap], t.overtaking, t.ways, t.word.clone());
    let was = now(&ed.line_tool);
    let t = &mut ed.line_tool;
    ui.horizontal_wrapped(|ui| {
        for w in What::ALL {
            ui.selectable_value(&mut t.what, w, w.label());
        }
    });
    let metres = |ui: &mut egui::Ui, name: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>| {
        ui.label(name);
        ui.add(egui::DragValue::new(v).range(range).speed(0.01).max_decimals(2).suffix(" m"));
    };
    ui.horizontal_wrapped(|ui| {
        if t.what != What::Erase {
            ui.selectable_value(&mut t.colour, Colour::Auto, tr("Yellow in the middle")).on_hover_text(tr("Yellow where the two ways of a road part, white everywhere else, as in Brazil"));
            ui.selectable_value(&mut t.colour, Colour::White, trc("a paint", "White"));
            ui.selectable_value(&mut t.colour, Colour::Yellow, trc("a paint", "Yellow"));
        }
        match t.what {
            What::Solid | What::Dashed | What::Double | What::SolidDashed | What::Road => {
                metres(ui, tr("Width"), &mut t.width, 0.05..=0.6);
                if matches!(t.what, What::Dashed | What::SolidDashed | What::Road) {
                    metres(ui, tr("Dash"), &mut t.dash, 0.3..=12.0);
                    metres(ui, tr("Gap"), &mut t.gap, 0.3..=18.0);
                }
                if t.what == What::Road {
                    check(ui, &mut t.overtaking, tr("Overtaking allowed")).on_hover_text(tr("One dashed line in the middle; else a double solid one"));
                }
            }
            What::Hatch => metres(ui, tr("Width"), &mut t.hatch, 0.5..=5.0),
            What::Stop => metres(ui, tr("Width"), &mut t.stop, 0.2..=1.0),
            What::Crossing => metres(ui, tr("Depth"), &mut t.depth, 2.0..=5.0),
            What::Arrow => {
                for (on, name) in t.ways.iter_mut().zip([trc("an arrow's way", "Left"), trc("an arrow's way", "Straight on"), trc("an arrow's way", "Right")]) {
                    check(ui, on, name);
                }
            }
            What::Word => {
                ui.add(egui::TextEdit::singleline(&mut t.word).desired_width(90.0).char_limit(12).hint_text(usual_word()));
            }
            What::Erase => {}
        }
    });
    let is = now(&ed.line_tool);
    if was.0 != is.0 {
        ed.cancel();
    }
    ed.replan |= was != is;
}

/// The Lines tool's tick in the Roads panel, as the brush's.
pub(super) fn lines_option(ui: &mut egui::Ui, ed: &mut Editor) {
    let others = |ed: &Editor| ed.road_brush.on || ed.bus_pocket || ed.fork_tool || ed.roundabout || ed.multi.on || ed.insert_crossing.on;
    let mut on = ed.line_tool.on;
    if check(ui, &mut on, icons::labelled(Icon::Edit, lines_name())).on_hover_text(lines_help()).changed() {
        ed.set_line_tool(on);
    } else if on && others(ed) && !ed.line_tool.others_were {
        ed.line_tool.on = false;
    }
    ed.line_tool.others_were = others(ed);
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
    let others = |ed: &Editor| ed.line_tool.on || ed.bus_pocket || ed.fork_tool || ed.roundabout || ed.multi.on || ed.insert_crossing.on;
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
        ui.set_max_width((view.width() - 24.0).clamp(200.0, 1100.0));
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
                    let on = ed.line_tool.on;
                    let r = pill(ui, Some(Icon::Edit), if wide || on { lines_name() } else { "" }, on, 28.0);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, lines_name()));
                    if r.on_hover_text(format!("{}\n{}", lines_name(), lines_help())).clicked() {
                        ed.set_line_tool(!on);
                    }
                    free_button(ui, ed, wide);
                    super::place_options::button(ui, ed, wide);
                });
                if ed.road_brush.on {
                    brush_changes(ui, ed);
                }
                if ed.line_tool.on {
                    line_options(ui, ed);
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
