//! The plant brush's options in the Objects tool: its presets, how it paints (a brush, an
//! outline, a line), the palette and its weights, how each item stands and where none goes.

use super::*;
use crate::scatter::EraseScope;

/// The brush's options, below its switch in the Objects tool.
pub(super) fn plant_brush(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library) {
    presets(ui, ed);
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        if radio(ui, !ed.plant_erase, icons::labelled(Icon::Brush, tr("Sow"))).on_hover_text(tr("Put the palette's items down")).clicked() {
            ed.plant_erase = false;
        }
        if radio(ui, ed.plant_erase, icons::labelled(Icon::Eraser, trc("clear ground by brush", "Clear"))).on_hover_text(tr("Take items away; what goes is chosen below")).clicked() {
            ed.plant_erase = true;
            ed.plant_line = false;
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.add_space(18.0);
        let brush = !ed.plant_area && !ed.plant_line;
        if radio(ui, brush, icons::labelled(Icon::Brush, tr("With the brush"))).on_hover_text(tr("Paint with the mouse held down; Shift+wheel: size")).clicked() {
            ed.plant_area = false;
            ed.plant_line = false;
            ed.plant_outline.clear();
        }
        if radio(ui, ed.plant_area, icons::labelled(Icon::Polygon, tr("In an outline"))).on_hover_text(tr("Click round an area (a wood, a park, a garden) and it is filled at once, or cleared")).clicked() {
            ed.plant_area = true;
            ed.plant_line = false;
        }
        if !ed.plant_erase && radio(ui, ed.plant_line, icons::labelled(Icon::LineUp, tr("Along a line"))).on_hover_text(tr("Click out a line (an avenue, a hedge, a row of posts); Enter or a click on its last point sets the items out along it")).clicked() {
            ed.plant_line = true;
            ed.plant_area = false;
        }
    });
    if let Some(n) = ed.plant_outline_estimate() {
        ui.label(RichText::new(format!("{} {n} {}", tr("About"), tr("plants (Enter: plant)"))).small().color(pal().text_dim));
    }
    let brush = !ed.plant_area && !ed.plant_line;
    egui::Grid::new("plants").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
        if brush {
            ui.label(tr("Size"));
            ui.add(egui::Slider::new(&mut ed.brush_radius, 3.0..=150.0).suffix(" m"));
            ui.end_row();
        }
        ui.label(icons::labelled(Icon::Spread, tr("Apart"))).on_hover_text(tr("How far the items stand from one another: the less, the denser"));
        ui.add(egui::Slider::new(&mut ed.plant_spacing, 0.5..=60.0).logarithmic(true).suffix(" m"));
        ui.end_row();
        if brush {
            ui.label(icons::labelled(Icon::Contrast, tr("Falloff"))).on_hover_text(tr("The outer part of the circle (the dashed ring shows where it starts) sows sparser and clears slower"));
            ui.add(egui::Slider::new(&mut ed.scatter.falloff, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            ui.end_row();
            ui.label(icons::labelled(Icon::Bolt, tr("Flow"))).on_hover_text(tr("How fast the brush fills or clears while held: at 100 % it clears at once"));
            ui.add(egui::Slider::new(&mut ed.scatter.flow, 0.05..=1.0).custom_formatter(|v, _| format!("{:.0} %", v * 100.0)));
            ui.end_row();
        }
    });
    if ed.plant_erase {
        erase_scope(ui, ed);
    }
    palette(ui, ed, lib);
    if ed.plant_line {
        line_options(ui, ed);
    }
    if !ed.plant_erase {
        placement(ui, ed);
        limits(ui, ed);
    }
}

/// The presets: pick one to set the brush, keep the brush under a name, throw one away.
fn presets(ui: &mut egui::Ui, ed: &mut Editor) {
    let name_id = Id::new("plant preset name");
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let mut chosen = None;
        egui::ComboBox::from_id_salt("plant presets").icon(combo_icon).width(ui.available_width() - 64.0).selected_text(icons::labelled(Icon::Bookmark, tr("Presets"))).show_ui(ui, |ui| {
            if ed.plant_presets.is_empty() {
                ui.label(RichText::new(tr("None kept yet")).color(pal().text_dim));
            }
            for (i, p) in ed.plant_presets.iter().enumerate() {
                let what = if p.mix.is_empty() { tr("keeps the palette").to_string() } else { format!("{} {}", p.mix.len(), tr("in the palette")) };
                if ui.selectable_label(false, &p.name).on_hover_text(format!("{} · {:.1} m · {what}", p.name, p.spacing)).clicked() {
                    chosen = Some(i);
                }
            }
        })
        .response
        .on_hover_text(tr("Brushes kept under a name: the palette and every setting"));
        if let Some(i) = chosen {
            ed.use_plant_preset(i);
        }
        let naming = ui.data(|d| d.get_temp::<String>(name_id)).is_some();
        if icons::small(ui, Icon::Save, tr("Keep the brush as a preset…")).clicked() && !naming {
            ui.data_mut(|d| d.insert_temp(name_id, String::new()));
        }
        ui.add_enabled_ui(!ed.plant_presets.is_empty(), |ui| {
            ui.menu_button(Icon::Delete.text(15.0), |ui| {
                for i in 0..ed.plant_presets.len() {
                    if ui.button(&ed.plant_presets[i].name).clicked() {
                        ed.plant_presets.remove(i);
                        ui.close();
                        break;
                    }
                }
            })
            .response
            .on_hover_text(tr("Throw a preset away"));
        });
    });
    // the name for the brush being kept
    let Some(mut name) = ui.data(|d| d.get_temp::<String>(name_id)) else { return };
    let mut done = false;
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let edit = ui.add(egui::TextEdit::singleline(&mut name).hint_text(tr("Name of the preset")).desired_width(ui.available_width() - 64.0));
        edit.request_focus();
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (icons::small(ui, Icon::Check, tr("Keep (a preset of this name is replaced)")).clicked() || enter) && !name.trim().is_empty() {
            ed.keep_plant_preset(&name);
            ed.toast(format!("{} «{}»", tr("Preset kept"), name.trim()));
            done = true;
        }
        if icons::small(ui, Icon::Close, tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = true;
        }
    });
    ui.data_mut(|d| {
        if done {
            d.remove::<String>(name_id);
        } else {
            d.insert_temp(name_id, name);
        }
    });
}

/// What Clear takes away.
fn erase_scope(ui: &mut egui::Ui, ed: &mut Editor) {
    let label = |s: EraseScope| match s {
        EraseScope::Palette => tr("Only the palette"),
        EraseScope::Plants => tr("Trees and the palette"),
        EraseScope::Everything => tr("Every object"),
    };
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        ui.label(icons::labelled(Icon::Eraser, tr("Takes:")));
        egui::ComboBox::from_id_salt("plant erase scope").icon(combo_icon).selected_text(label(ed.scatter.erase)).show_ui(ui, |ui| {
            for s in [EraseScope::Palette, EraseScope::Plants, EraseScope::Everything] {
                ui.selectable_value(&mut ed.scatter.erase, s, label(s));
            }
        })
        .response
        .on_hover_text(tr("Every object leaves start points, objects others hang on and objects with traffic paths (stops, car parks)"));
    });
}

/// The palette: what the brush sows, each with how often it is picked.
fn palette(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library) {
    if ed.plant_mix.is_empty() {
        ui.label(RichText::new(tr("Sows the object chosen below. Shift+click entries (or right-click: \"Add to the plant mix\") to select several at random. Clearing takes trees and the mix's objects.")).small().color(pal().text_dim));
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Mix (picked at random):")).small().color(pal().text_dim));
        if ui.small_button(tr("Clear")).clicked() {
            ed.plant_mix.clear();
        }
    });
    let total: f32 = ed.plant_mix.iter().map(|m| ed.scatter.weight(m).max(0.0)).sum();
    let mut drop = None;
    for (i, rel) in ed.plant_mix.iter().enumerate() {
        ui.horizontal(|ui| {
            let mut w = ed.scatter.weight(rel);
            let share = if total > 0.0 { w.max(0.0) / total * 100.0 } else { 0.0 };
            if ui.add(egui::DragValue::new(&mut w).range(0.0..=20.0).speed(0.05).max_decimals(2).prefix("×")).on_hover_text(format!("{} ({share:.0} %)", tr("How often it is picked against the others; 0: never"))).changed() {
                ed.scatter.set_weight(rel, w);
            }
            ui.label(RichText::new(lib.find(rel).map(|a| a.name.clone()).unwrap_or_else(|| rel.clone())).small());
            if icons::small(ui, Icon::Delete, tr("Out of the mix")).clicked() {
                drop = Some(i);
            }
        });
    }
    if let Some(i) = drop {
        ed.plant_mix.remove(i);
    }
}

/// Rows along the line.
fn line_options(ui: &mut egui::Ui, ed: &mut Editor) {
    let o = &mut ed.scatter;
    egui::CollapsingHeader::new(icons::heading(Icon::LineUp, tr("Along the line"))).icon(group_icon).id_salt("plant line").default_open(true).show(ui, |ui| {
        egui::Grid::new("plant line grid").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
            ui.label(icons::labelled(Icon::Spread, tr("From the line"))).on_hover_text(tr("Rows this far from the line; 0: on the line itself"));
            ui.add(egui::Slider::new(&mut o.line_offset, 0.0..=30.0).suffix(" m"));
            ui.end_row();
            ui.label(icons::labelled(Icon::Shuffle, tr("Sideways"))).on_hover_text(tr("Each item shifted sideways at random up to this far"));
            ui.add(egui::Slider::new(&mut o.line_jitter, 0.0..=10.0).suffix(" m"));
            ui.end_row();
        });
        ui.add_enabled_ui(o.line_offset > 0.0, |ui| {
            check(ui, &mut o.line_both, icons::labelled(Icon::Swap, tr("Rows on both sides"))).on_hover_text(tr("A row either side of the line (else only on its right)"));
        });
        check(ui, &mut o.line_face, icons::labelled(Icon::Route, tr("Turned along the line"))).on_hover_text(tr("Each item faces along the line, the row on the left the other way (R adds a turn); else as the turn below says"));
    });
}

/// How each item stands: turned, sized, tilted, on the slope.
fn placement(ui: &mut egui::Ui, ed: &mut Editor) {
    let o = &mut ed.scatter;
    egui::CollapsingHeader::new(icons::heading(Icon::Rotate, tr("How items stand"))).icon(group_icon).id_salt("plant placement").default_open(false).show(ui, |ui| {
        egui::Grid::new("plant placement grid").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
            ui.label(icons::labelled(Icon::Rotate, tr("Turn ±"))).on_hover_text(tr("Each item turned at random up to this far either way of the heading (R turns it); 180°: any way"));
            ui.add(egui::Slider::new(&mut o.turn, 0.0..=180.0).suffix("°"));
            ui.end_row();
            ui.label(icons::labelled(Icon::Scale, tr("Size"))).on_hover_text(tr("Each item a random size between these, in steps of 0.1: each size is a scaled copy of the object's file"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut o.scale_min).range(0.2..=5.0).speed(0.01).max_decimals(1).prefix("×"));
                ui.label("–");
                ui.add(egui::DragValue::new(&mut o.scale_max).range(0.2..=5.0).speed(0.01).max_decimals(1).prefix("×"));
            });
            ui.end_row();
            ui.label(icons::labelled(Icon::Slope, tr("Lean"))).on_hover_text(tr("Each item leant at random up to this far"));
            ui.add(egui::Slider::new(&mut o.tilt, 0.0..=30.0).suffix("°"));
            ui.end_row();
        });
        check(ui, &mut o.follow_slope, icons::labelled(Icon::Terrain, tr("Tilted with the slope"))).on_hover_text(tr("Items lean as the ground under them does (else they stand upright: trees grow upright)"));
    });
}

/// Where no item goes.
fn limits(ui: &mut egui::Ui, ed: &mut Editor) {
    let textures: Vec<String> = ed.doc.as_ref().map(|d| d.global.ground_textures.iter().map(|g| g.texture.clone()).collect()).unwrap_or_default();
    let o = &mut ed.scatter;
    egui::CollapsingHeader::new(icons::heading(Icon::Block, tr("Where items go"))).icon(group_icon).id_salt("plant limits").default_open(false).show(ui, |ui| {
        ui.horizontal(|ui| {
            check(ui, &mut o.avoid_roads, icons::labelled(Icon::Road, tr("Not on roads, nor within"))).on_hover_text(tr("Keeps off roads, rails and paths, and this far round them"));
            ui.add_enabled(o.avoid_roads, egui::DragValue::new(&mut o.road_gap).range(0.0..=30.0).speed(0.1).suffix(" m"));
        });
        check(ui, &mut o.avoid_water, icons::labelled(Icon::Water, tr("Not in water"))).on_hover_text(tr("Keeps off where a tile's water covers the ground"));
        ui.horizontal(|ui| {
            check(ui, &mut o.avoid_objects, icons::labelled(Icon::Building, tr("Not on objects, nor within"))).on_hover_text(tr("Keeps off the ground plan of other objects (houses, stops, fences) and this far round it"));
            ui.add_enabled(o.avoid_objects, egui::DragValue::new(&mut o.object_gap).range(0.0..=30.0).speed(0.1).suffix(" m"));
        });
        egui::Grid::new("plant limits grid").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
            ui.label(icons::labelled(Icon::Slope, tr("Steepest"))).on_hover_text(tr("Not where the ground is steeper than this; 90°: anywhere"));
            ui.add(egui::Slider::new(&mut o.max_slope, 0.0..=90.0).suffix("°"));
            ui.end_row();
        });
        ui.horizontal(|ui| {
            check(ui, &mut o.height_limit, icons::labelled(Icon::SideView, tr("Only between heights"))).on_hover_text(tr("Only where the ground is between these heights (above the sea, as the map gives them)"));
        });
        if o.height_limit {
            ui.horizontal(|ui| {
                ui.add_space(24.0);
                ui.add(egui::DragValue::new(&mut o.height_lo).speed(0.5).suffix(" m"));
                ui.label("–");
                ui.add(egui::DragValue::new(&mut o.height_hi).speed(0.5).suffix(" m"));
            });
        }
        // the map's ground textures: on which of them only
        ui.label(icons::labelled(Icon::Texture, tr("Only on these ground textures:"))).on_hover_text(tr("None ticked: on any ground. A texture shows where it is painted over half"));
        if textures.is_empty() {
            ui.label(RichText::new(tr("The map has no ground textures")).small().color(pal().text_dim));
        }
        for t in &textures {
            let mut on = o.grounds.iter().any(|g| g.eq_ignore_ascii_case(t));
            let name = t.rsplit(['\\', '/']).next().unwrap_or(t);
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                if check(ui, &mut on, name).on_hover_text(t.as_str()).changed() {
                    o.grounds.retain(|g| !g.eq_ignore_ascii_case(t));
                    if on {
                        o.grounds.push(t.clone());
                    }
                }
            });
        }
        let other = o.grounds.iter().filter(|g| !textures.iter().any(|t| t.eq_ignore_ascii_case(g))).count();
        if other > 0 {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{other} {}", tr("not on this map (left out)"))).small().color(pal().text_dim));
                if icons::small(ui, Icon::Delete, tr("Forget them")).clicked() {
                    o.grounds.retain(|g| textures.iter().any(|t| t.eq_ignore_ascii_case(g)));
                }
            });
        }
    });
}
