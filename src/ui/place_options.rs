//! The "Placing options" window, in both modes: where what is built goes and what pulls it, how
//! it follows the ground, which way it faces, and how to make a road that is there gentler.

use super::*;

fn name() -> &'static str {
    tr("Placing options")
}

pub(super) fn help() -> &'static str {
    tr("Where roads, walls and objects go, what pulls them, how they follow the ground, an exact turn, and gentler bends and climbs for roads that are there")
}

/// The button that opens the window (`text`: with its name).
pub(super) fn button(ui: &mut egui::Ui, ed: &mut Editor, text: bool) {
    let r = super::easy::pill(ui, Some(Icon::Tune), if text { name() } else { "" }, ed.place_options, 28.0);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, ed.place_options, name()));
    if r.on_hover_text(format!("{}\n{}", name(), help())).clicked() {
        ed.place_options = !ed.place_options;
    }
}

pub fn show(ctx: &egui::Context, ed: &mut Editor, view: egui::Rect) {
    if !ed.place_options || ed.doc.is_none() {
        return;
    }
    let mut open = true;
    let at = egui::pos2((view.right() - 330.0).max(view.left()), view.top() + 70.0);
    egui::Window::new(icons::labelled(Icon::Tune, name())).id(Id::new("placing options")).open(&mut open).default_pos(at).default_width(300.0).resizable(true).vscroll(true).show(ctx, |ui| {
        // (what is drawn next is planned again with what is set here)
        ed.replan |= ui.ui_contains_pointer() || ctx.memory(|m| m.focused().is_some());
        where_to(ui, ed);
        if ed.tool == Tool::Roads {
            ui.separator();
            roads(ui, ed);
        } else if ed.places_objects() {
            ui.separator();
            heading(ui, tr("The object about to be placed"));
            turn(ui, ed, ed.place_heading, true);
            ui.horizontal(|ui| {
                ui.label(tr("Height over the ground"));
                ui.add(egui::DragValue::new(&mut ed.place_lift).range(-20.0..=200.0).speed(0.02).max_decimals(2).suffix(" m"));
            });
        } else if ed.selected.is_some() {
            ui.separator();
            selected(ui, ed);
        } else {
            ui.label(RichText::new(tr("Select a road or an object to turn it or make it gentler")).small().color(pal().text_dim));
        }
    });
    ed.place_options = open;
}

fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).strong().color(pal().text_strong));
}

fn metres(v: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v).speed(0.05).max_decimals(2).suffix(" m")
}

/// What pulls what is built to a place of its choosing.
fn where_to(ui: &mut egui::Ui, ed: &mut Editor) {
    heading(ui, tr("What pulls it"));
    let mut free = ed.is_free();
    if check(ui, &mut free, icons::labelled(Icon::LinkOff, tr("Nothing: exactly where I click"))).on_hover_text(super::draw_bar::free_help()).changed() {
        ed.toggle_free();
    }
    check(ui, &mut ed.snap_roads, tr("Ends of roads and walls, junctions"));
    ui.horizontal(|ui| {
        check(ui, &mut ed.align_to_road, tr("Objects to the nearest road, within"));
        ui.add(metres(&mut ed.align_reach).range(1.0..=500.0));
    });
    ui.horizontal(|ui| {
        check(ui, &mut ed.snap_grid, tr("A grid of"));
        ui.add(metres(&mut ed.grid_step).range(0.01..=1000.0));
    });
    ui.horizontal(|ui| {
        check(ui, &mut ed.snap_angle, tr("Directions in steps of"));
        ui.add(egui::DragValue::new(&mut ed.angle_step).range(0.01..=180.0).speed(0.1).max_decimals(2).suffix("°"));
    });
    check(ui, &mut ed.snap_surface, tr("Road edges and the faces of objects"));
}

fn roads(ui: &mut egui::Ui, ed: &mut Editor) {
    heading(ui, tr("How it is drawn"));
    super::draw_bar::modes(ui, ed, true, false);
    let mut corners = ed.corners;
    if check(ui, &mut corners, tr("Corners: each piece in any direction")).on_hover_text(tr("The next piece of a wall or a road goes straight to where you click, at any angle to the one before. Off, it goes on the way that one ran, in a bend")).changed() {
        ed.set_corners(corners);
    }
    check(ui, &mut ed.keep_drawing, tr("Go on drawing from the end of the road just built"));
    check(ui, &mut ed.auto_junctions, tr("Make junctions where roads meet"));
    ui.separator();
    heading(ui, tr("The ground"));
    check(ui, &mut ed.auto_terrain, tr("It follows the ground")).on_hover_text(tr("Off: it runs level from where it starts"));
    check(ui, &mut ed.keep_height, tr("Keep the height (bridge, embankment)"));
    check(ui, &mut ed.follow_ground, tr("Shape the ground under the road"));
    check(ui, &mut ed.smooth_ramp, tr("Smooth ramp between road ends of different heights"));
}

/// A direction to type, and turns by a little or a lot.
fn turn(ui: &mut egui::Ui, ed: &mut Editor, now: f64, placing: bool) {
    ui.horizontal(|ui| {
        ui.label(tr("Direction"));
        let mut h = now;
        // (typed, not dragged: each change of a selected thing is a step of its own to undo)
        let r = ui.add(egui::DragValue::new(&mut h).speed(0.0).update_while_editing(false).max_decimals(2).suffix("°"));
        let r = r.on_hover_text(if placing { tr("Click to type it. Lined up with a road, it is counted from the road") } else { tr("Click to type it: degrees from north, clockwise") });
        if r.changed() && (h - now).abs() > 1e-6 {
            ed.turn_exactly(h - now);
        }
    });
    ui.horizontal_wrapped(|ui| {
        for d in [-90.0, -10.0, -1.0, -0.1, 0.1, 1.0, 10.0, 90.0] {
            if ui.button(format!("{d:+}°")).clicked() {
                ed.turn_exactly(d);
            }
        }
    });
}

fn selected(ui: &mut egui::Ui, ed: &mut Editor) {
    let Some(sel) = ed.selected else { return };
    heading(ui, tr("What is selected"));
    if let Some(o) = ed.doc.as_ref().and_then(|d| crate::selection::origin_of(d, sel)) {
        turn(ui, ed, crate::roads::norm_deg(o.heading), false);
    }
    let Sel::Spline(k, id) = sel else { return };
    ui.separator();
    heading(ui, tr("Make the road gentler"));
    if ui.button(icons::labelled(Icon::Road, trc("subject of a sentence", "The whole road"))).on_hover_text(tr("Selects every piece of it, for what is below")).clicked() {
        ed.select_chain(k, id);
    }
    if ui.button(icons::labelled(Icon::Ground, tr("Lay them on the ground"))).on_hover_text(crate::ui_edit::lay_help()).clicked() {
        ed.lay_selected_on_ground();
    }
    let mut done = Ok(());
    if ui.button(icons::labelled(Icon::Arc, tr("Smoother bends"))).on_hover_text(tr("The selected pieces become one gentle bend between their two ends, which stay where they are")).clicked() {
        done = ed.smooth_selected_bends();
    }
    if ui.button(icons::labelled(Icon::Slope, tr("Smoother climb"))).on_hover_text(tr("The selected pieces climb in one even curve from end to end, with no bumps nor kinks; the ground is shaped to them")).clicked() {
        done = ed.smooth_selected_climb();
    }
    if let Err(why) = done {
        ed.error(why);
    }
}
