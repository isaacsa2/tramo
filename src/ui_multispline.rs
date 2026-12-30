//! The Multi-Spline tool's panel in the Roads tool (the set's spline types, their gaps, the
//! layouts kept by name) and the properties' "Make parallel" for several selected splines.

use egui::{Margin, RichText, Vec2};

use crate::doc::Sel;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::library::Library;
use crate::multispline::align::Spacing;
use crate::multispline::{Between, Guide, Row, Saved};
use crate::theme::pal;
use crate::ui::{check, prop_row};

use crate::editor::multi_tool::PREVIEW_LIMIT;
use crate::ui_spline::setlook::{Band, SetLook};

fn name_of(lib: &Library, rel: &str) -> String {
    lib.find(rel).map(|a| a.name.clone()).unwrap_or_else(|| rel.rsplit('\\').next().unwrap_or(rel).to_string())
}

fn icon_button(ui: &mut egui::Ui, icon: Icon, on: bool, enabled: bool, tip: &str) -> bool {
    ui.add_enabled(enabled, egui::Button::new(icon.text(15.0)).selected(on)).on_hover_text(tip).on_disabled_hover_text(tip).clicked()
}

/// The tool's tick box in the Roads tool and, while it is on, the set's layout.
pub fn tool_options(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library, look: &mut SetLook) {
    let others = ed.bus_pocket || ed.fork_tool || ed.roundabout;
    let r = check(ui, &mut ed.multi.on, icons::labelled(Icon::Layers, tr("Multi-Spline Tool")));
    let r = r.on_hover_text(tr("Draw several splines side by side at once (a pavement, the road, a tram track, a pavement): list the spline types from left to right with the gaps between them, then click where the set starts and where it goes. Every row is laid as an exact parallel of the line drawn, bends included, at the same heights; ends that land on a free road end are joined to it. One undo takes a whole set away"));
    if r.changed() {
        ed.multi.stop();
        if ed.multi.on {
            ed.bus_pocket = false;
            ed.fork_tool = false;
            ed.roundabout = false;
        }
        ed.replan = true;
    } else if ed.multi.on && others && !ed.multi.others_were {
        // (another of the Roads tool's tools ticked: this one gives way)
        ed.multi.on = false;
        ed.multi.stop();
    }
    ed.multi.others_were = ed.bus_pocket || ed.fork_tool || ed.roundabout;
    if !ed.multi.on {
        return;
    }
    egui::Frame::new().inner_margin(Margin { left: 18, ..Default::default() }).show(ui, |ui| {
        saved_sets(ui, ed);
        ui.add_space(4.0);
        let before = ed.multi.layout.clone();
        rows(ui, ed, lib);
        set_preview(ui, ed, look);
        spacing(ui, ed, lib);
        if ed.multi.layout != before {
            ed.multi.layout.fix_guide();
            // (the plan of the old rows dropped now: drawn this frame it would not match them)
            ed.multi.plan = None;
            ed.replan = true;
        }
        ui.label(RichText::new(tr("Click where the set starts and where it goes; start on a road's free end to go on from it. Shift: straight on. Right-click or Esc stops")).small().color(pal().text_dim));
        if let Some(why) = ed.multi.plan.as_ref().and_then(|p| p.problem) {
            ui.label(RichText::new(why).small().color(pal().error));
        }
    });
}

/// The layouts kept by name: pick one, keep the one being made under a name, or forget one.
fn saved_sets(ui: &mut egui::Ui, ed: &mut Editor) {
    if ed.multi.saved.is_none() {
        ed.multi.saved = Some(ed.content_dir.as_deref().map(Saved::load).unwrap_or_default());
    }
    let names: Vec<String> = ed.multi.saved.as_ref().map(|s| s.layouts.iter().map(|l| l.name.clone()).collect()).unwrap_or_default();
    let mut picked: Option<String> = None;
    ui.horizontal(|ui| {
        ui.label(Icon::Bookmark.text(15.0).color(pal().text_dim)).on_hover_text(tr("Sets kept by name"));
        let shown = if names.is_empty() { tr("No sets kept yet").to_string() } else { tr("Kept sets…").to_string() };
        egui::ComboBox::from_id_salt("multi sets").width(150.0).selected_text(shown).show_ui(ui, |ui| {
            for n in &names {
                if ui.selectable_label(ed.multi.name == *n, n).clicked() {
                    picked = Some(n.clone());
                }
            }
        })
        .response
        .on_hover_text(tr("Put a set kept before in place of the one shown"));
    });
    if let Some(n) = picked {
        if let Some(l) = ed.multi.saved.as_ref().and_then(|s| s.layouts.iter().find(|l| l.name == n)).cloned() {
            ed.multi.layout = l;
            ed.multi.name = n;
            ed.multi.stop();
            ed.replan = true;
        }
    }
    let mut save = false;
    let mut forget = false;
    ui.horizontal(|ui| {
        ui.add(egui::TextEdit::singleline(&mut ed.multi.name).desired_width(120.0).hint_text(tr("Name"))).on_hover_text(tr("The name the set is kept under"));
        let can = !ed.multi.name.trim().is_empty() && !ed.multi.layout.rows.is_empty();
        save = icon_button(ui, Icon::Save, false, can, tr("Keep this set under the name (one of that name is replaced)"));
        let known = names.iter().any(|n| n.eq_ignore_ascii_case(ed.multi.name.trim()));
        forget = icon_button(ui, Icon::Delete, false, known, tr("Forget the set of this name"));
    });
    if !(save || forget) {
        return;
    }
    let name = ed.multi.name.trim().to_string();
    let saved = ed.multi.saved.get_or_insert_with(Saved::default);
    if save {
        let mut l = ed.multi.layout.clone();
        l.name = name.clone();
        saved.put(l);
    } else {
        saved.remove(&name);
    }
    let result = match ed.content_dir.as_deref() {
        Some(c) => saved.save(c).map_err(|e| e.to_string()),
        None => Err(tr("No content folder").to_string()),
    };
    match result {
        Ok(()) if save => ed.toast(format!("{} {name}", tr("Set kept:"))),
        Ok(()) => ed.toast(format!("{} {name}", tr("Set forgotten:"))),
        Err(e) => ed.error(format!("{} {e}", tr("The sets could not be written:"))),
    }
}

/// The set's spline types from left to right, each with its gap, its turn and its way.
fn rows(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library) {
    ui.label(RichText::new(tr("Splines from left to right across the way you draw:")).small().color(pal().text_dim));
    let chosen = ed.road_type.clone();
    let between = ed.multi.layout.between;
    let n = ed.multi.layout.rows.len();
    let mut swap: Option<(usize, usize)> = None;
    let mut remove: Option<usize> = None;
    egui::Grid::new("multi rows").num_columns(2).spacing(Vec2::new(4.0, 3.0)).show(ui, |ui| {
        for i in 0..n {
            let row = &mut ed.multi.layout.rows[i];
            ui.label(RichText::new(format!("{}.", i + 1)).color(pal().text_dim));
            ui.vertical(|ui| {
                ui.label(RichText::new(crate::ui::short(&name_of(lib, &row.file), 30)).color(pal().text_strong)).on_hover_text(&row.file);
                ui.horizontal(|ui| {
                    if i > 0 {
                        let tip = match between {
                            Between::Edges => tr("Free space between this row's edge and the edge of the row before it. Negative: the rows overlap"),
                            Between::Centres => tr("Distance from the centre line of the row before it to this one's. Negative: this row's centre is to the left"),
                        };
                        ui.add(egui::DragValue::new(&mut row.gap).speed(0.05).max_decimals(2).suffix(" m")).on_hover_text(tip);
                    }
                    if icon_button(ui, Icon::Flip, row.mirror, true, tr("Mirrored: its left and right swapped (a pavement's kerb turned to face the road)")) {
                        row.mirror = !row.mirror;
                    }
                    if icon_button(ui, Icon::Reverse, row.reverse, true, tr("Runs against the way you draw (the other carriageway, the other track)")) {
                        row.reverse = !row.reverse;
                    }
                    if icon_button(ui, Icon::Up, false, i > 0, tr("One place to the left")) {
                        swap = Some((i - 1, i));
                    }
                    if icon_button(ui, Icon::Down, false, i + 1 < n, tr("One place to the right")) {
                        swap = Some((i, i + 1));
                    }
                    if icon_button(ui, Icon::Dropper, false, chosen.is_some(), tr("Make it the type chosen in the catalogue")) {
                        if let Some(c) = &chosen {
                            row.file = c.clone();
                            row.half = lib.find(c).map(|a| a.half_width as f64).unwrap_or(row.half);
                        }
                    }
                    if icon_button(ui, Icon::Delete, false, true, tr("Take this row out of the set")) {
                        remove = Some(i);
                    }
                });
            });
            ui.end_row();
        }
    });
    if let Some((a, b)) = swap {
        // (the gaps stay with their places: the space between the first and second is still that)
        let rows = &mut ed.multi.layout.rows;
        let (ga, gb) = (rows[a].gap, rows[b].gap);
        rows.swap(a, b);
        rows[a].gap = ga;
        rows[b].gap = gb;
    }
    if let Some(i) = remove {
        ed.multi.layout.rows.remove(i);
    }
    let add = ui.add_enabled(chosen.is_some(), egui::Button::new(icons::labelled(Icon::Add, tr("Add the chosen type"))));
    let add = add.on_hover_text(tr("Add the spline type chosen in the catalogue as a new row on the right of the set")).on_disabled_hover_text(tr("Pick a spline type in the catalogue first"));
    if add.clicked() {
        if let Some(c) = chosen {
            let half = lib.find(&c).map(|a| a.half_width as f64).unwrap_or(1.0);
            let gap = match (between, ed.multi.layout.rows.last()) {
                (Between::Centres, Some(p)) => p.half + half,
                _ => 0.0,
            };
            ed.multi.layout.rows.push(Row { file: c, half, gap, mirror: false, reverse: false });
        }
    }
}

/// The rows side by side, in 3D and across, while the gaps are being chosen.
fn set_preview(ui: &mut egui::Ui, ed: &Editor, look: &mut SetLook) {
    ui.add_space(4.0);
    let off = ed.multi.layout.offsets();
    let bands: Vec<Band> = ed.multi.layout.rows.iter().zip(off).map(|(r, offset)| Band { file: r.file.clone(), half: r.half, offset, mirror: r.mirror, reverse: r.reverse }).collect();
    look.show(ui, &bands);
}

/// What the gaps measure, which line is drawn, and the gaps set all at once.
fn spacing(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library) {
    let l = &mut ed.multi.layout;
    if l.rows.is_empty() {
        return;
    }
    ui.add_space(4.0);
    let names: Vec<String> = l.rows.iter().map(|r| crate::ui::short(&name_of(lib, &r.file), 18)).collect();
    let mut problem = None;
    egui::Grid::new("multi spacing").num_columns(2).spacing(Vec2::new(6.0, 4.0)).show(ui, |ui| {
        prop_row(ui, tr("Gaps measured"), |ui| {
            ui.selectable_value(&mut l.between, Between::Edges, tr("edge to edge")).on_hover_text(tr("Each gap is the free space from one row's edge to the next one's"));
            ui.selectable_value(&mut l.between, Between::Centres, tr("centre to centre")).on_hover_text(tr("Each gap is the distance from one row's centre line to the next one's"));
        });
        prop_row(ui, tr("Line drawn"), |ui| {
            let label = |g: Guide| match g {
                Guide::Middle => tr("middle of the set").to_string(),
                Guide::Row(i) => format!("{} {}: {}", tr("row"), i + 1, names.get(i).cloned().unwrap_or_default()),
            };
            egui::ComboBox::from_id_salt("multi guide").width(150.0).selected_text(label(l.guide)).show_ui(ui, |ui| {
                ui.selectable_value(&mut l.guide, Guide::Middle, label(Guide::Middle));
                for i in 0..names.len() {
                    ui.selectable_value(&mut l.guide, Guide::Row(i), label(Guide::Row(i)));
                }
            })
            .response
            .on_hover_text(tr("The line you draw with the mouse: the middle of the whole set or the centre line of one row"));
        });
        let key = egui::Id::new("multi same gap");
        let mut gap: f64 = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || 0.5));
        prop_row(ui, tr("Same gap for all"), |ui| {
            ui.add(egui::DragValue::new(&mut gap).speed(0.05).max_decimals(2).suffix(" m")).on_hover_text(tr("The gap to give every row"));
            if ui.button(Icon::Spread.text(15.0)).on_hover_text(tr("Give every row this gap")).clicked() {
                l.set_all_gaps(gap);
            }
        });
        ui.data_mut(|d| d.insert_temp(key, gap));
        let key = egui::Id::new("multi total width");
        let mut total: f64 = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || 20.0));
        prop_row(ui, tr("Total width"), |ui| {
            ui.add(egui::DragValue::new(&mut total).speed(0.1).range(0.5..=400.0).max_decimals(2).suffix(" m")).on_hover_text(tr("How wide the whole set is to be: from outer edge to outer edge (gaps between edges), or from the first centre line to the last"));
            if ui.button(Icon::Fit.text(15.0)).on_hover_text(tr("Make the gaps equal so the set is this wide")).clicked() {
                problem = l.spread(total).err();
            }
        });
        ui.data_mut(|d| d.insert_temp(key, total));
    });
    if let Some(p) = problem {
        ed.error(p);
    }
    let w = ed.multi.layout.width();
    ui.label(RichText::new(format!("{} {w:.2} m", tr("Width of the set:"))).small().color(pal().text_dim));
}

/// "Make parallel" for several selected splines: the others laid again beside the one
/// selected first, at their distances, at steps, or at equal gaps.
pub fn align_section(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library) {
    let sels = ed.selection();
    let splines = sels.iter().filter(|s| matches!(s, Sel::Spline(..))).count();
    if splines < 2 {
        return;
    }
    egui::Frame::new().inner_margin(Margin::symmetric(8, 4)).show(ui, |ui| {
        ui.label(RichText::new(tr("Make parallel")).strong()).on_hover_text(tr("The other selected roads and splines laid again as exact parallels of the one selected first (the reference), over the stretch they run beside it: hand-drawn pavements, tracks and carriageways lined up. Each keeps its type, its direction and its links"));
        let reference = ed.align_reference().and_then(|(k, id)| ed.doc.as_ref().and_then(|d| d.spline(k, id)).map(|s| name_of(lib, &s.file)));
        let reference = reference.unwrap_or_else(|| tr("none (select a spline first)").to_string());
        ui.label(RichText::new(format!("{} {reference}", tr("Reference:"))).small().color(pal().text_dim)).on_hover_text(tr("The spline selected first stays as it is; the others line up with it"));
        let p = &mut ed.multi.align;
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut p.spacing, Spacing::Keep, tr("Keep distances")).on_hover_text(tr("Each stays about as far from the reference as it is now, made exactly parallel"));
            ui.selectable_value(&mut p.spacing, Spacing::Step, tr("At steps")).on_hover_text(tr("On each side, one after another at the gap given from the reference and from each other"));
            ui.selectable_value(&mut p.spacing, Spacing::Equal, tr("Equal gaps")).on_hover_text(tr("The farthest on each side stays where it is; those between are spread at equal gaps"));
        });
        if p.spacing != Spacing::Keep {
            ui.horizontal(|ui| {
                if p.spacing == Spacing::Step {
                    ui.add(egui::DragValue::new(&mut p.step).speed(0.05).range(0.0..=200.0).max_decimals(2).suffix(" m")).on_hover_text(tr("The gap from the reference to the first on each side, and between the next ones"));
                }
                ui.selectable_value(&mut p.between, Between::Edges, tr("edge to edge")).on_hover_text(tr("Gaps are the free space between the splines' edges"));
                ui.selectable_value(&mut p.between, Between::Centres, tr("centre to centre")).on_hover_text(tr("Gaps are the distances between the splines' centre lines"));
            });
        }
        check(ui, &mut p.heights, tr("Take the reference's heights")).on_hover_text(tr("Each lies at the reference's height beside it, its banking carried out to it; off, each keeps how far above or below the reference it lies"));
        check(ui, &mut ed.multi.align_preview, tr("Show where they go")).on_hover_text(tr("Draw the splines as they would be, in blue, before you make them so"));
        let plan = (splines <= PREVIEW_LIMIT).then(|| ed.align_plan(lib));
        ed.multi.align_ghost = match &plan {
            Some(Ok(v)) if ed.multi.align_preview => v.iter().flat_map(|m| m.new.iter().cloned()).collect(),
            _ => Vec::new(),
        };
        ed.multi.align_shown.set(true);
        match &plan {
            Some(Ok(v)) => {
                let list: Vec<String> = v.iter().map(|m| format!("{:+.2}", m.offset)).collect();
                ui.label(RichText::new(format!("{} {} ({} m)", tr("To line up:"), v.len(), list.join(", "))).small().color(pal().text_dim)).on_hover_text(tr("How far each will lie right of the reference (negative: left), the way the reference runs"));
            }
            Some(Err(e)) if !e.is_empty() => {
                ui.label(RichText::new(*e).small().color(pal().error));
            }
            _ => {}
        }
        let ok = !matches!(plan, Some(Err(_)));
        if ui.add_enabled(ok, egui::Button::new(icons::labelled(Icon::Straighten, tr("Make parallel")))).on_hover_text(tr("Lay the other selected splines again beside the reference, as shown; one undo puts them back")).clicked() {
            let n = ed.align_selected(lib);
            if n > 0 {
                ed.toast(format!("{} {n}", tr("Made parallel:")));
            }
        }
    });
}
