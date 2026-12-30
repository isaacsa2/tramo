//! The Road types window's rows of objects of a road type (see [`crate::road_type_rows`]): each
//! row's object, what it is put beside, its step, height and turn; the button that lays them on
//! every road of the type on the map, and the one that makes the type's junctions again after
//! the type was changed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::SystemTime;

use egui::{RichText, Vec2};

use crate::editor::Editor;
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::library::Library;
use crate::road_type_rows::{Anchor, Section, TypeRow, TypeRows};
use crate::theme::pal;
use crate::ui::check;

thread_local! {
    /// The cross-sections read, by road type, with the time their file was written.
    static SECTIONS: RefCell<HashMap<String, (Option<SystemTime>, Section)>> = RefCell::new(HashMap::new());
}

/// Road type `rel`'s cross-section, read again when its file changed.
fn section_of(roots: &Roots, rel: &str) -> Section {
    let path = roots.resolve(rel);
    let when = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    SECTIONS.with(|c| {
        let mut c = c.borrow_mut();
        match c.get(&rel.to_lowercase()) {
            Some((t, s)) if *t == when => s.clone(),
            _ => {
                let s = Section::read(&path).unwrap_or_default();
                c.insert(rel.to_lowercase(), (when, s.clone()));
                s
            }
        }
    })
}

fn anchor_name(a: Anchor, sec: &Section) -> String {
    match a {
        Anchor::Line => tr("The spline's line").to_string(),
        Anchor::Left => tr("Left edge").to_string(),
        Anchor::Right => tr("Right edge").to_string(),
        Anchor::Path(p) => {
            let kind = match sec.kinds.get(p.max(0) as usize) {
                Some(0) => trc("a road type", "Street"),
                Some(1) => tr("Footway"),
                Some(2) => tr("Rail"),
                _ => "?",
            };
            format!("{} #{p} · {kind}", tr("Lane"))
        }
    }
}

/// One row's settings; whether they changed.
fn row(ui: &mut egui::Ui, i: usize, r: &mut TypeRow, sec: &Section) -> bool {
    let before = r.clone();
    egui::Grid::new(("type row", i)).num_columns(2).spacing(Vec2::new(6.0, 3.0)).show(ui, |ui| {
        if !r.parking {
            ui.label(tr("Beside"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("row anchor", i)).width(150.0).selected_text(anchor_name(r.anchor, sec)).show_ui(ui, |ui| {
                    for a in [Anchor::Line, Anchor::Left, Anchor::Right].into_iter().chain((0..sec.paths.len()).map(|p| Anchor::Path(p as i32))) {
                        ui.selectable_value(&mut r.anchor, a, anchor_name(a, sec));
                    }
                });
                ui.add(egui::DragValue::new(&mut r.offset).speed(0.05).max_decimals(2).prefix("+ ").suffix(" m")).on_hover_text(tr("From there, to the right of the road type's way; negative: left"));
            });
            ui.end_row();
        }
        ui.label(tr("Every"));
        ui.add(egui::DragValue::new(&mut r.step).speed(0.1).range(0.5..=500.0).suffix(" m"));
        ui.end_row();
        ui.label(tr("Height"));
        ui.add(egui::DragValue::new(&mut r.height).speed(0.02).suffix(" m"));
        ui.end_row();
        ui.label(trc("noun: rotation", "Turn"));
        ui.add(egui::DragValue::new(&mut r.turn).speed(1.0).range(-360.0..=360.0).suffix("°"));
        ui.end_row();
        ui.label(tr("Free at each end"));
        ui.add(egui::DragValue::new(&mut r.margin).speed(0.1).range(0.0..=200.0).suffix(" m")).on_hover_text(tr("Kept free at the start and the end of each road"));
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        if !r.parking {
            check(ui, &mut r.both, tr("Both sides"));
        }
        check(ui, &mut r.tilt, tr("Lean with the road"));
    });
    if r.anchor != before.anchor || r.offset != before.offset {
        r.x = r.place(sec).unwrap_or(r.x);
    }
    *r != before
}

/// The section for road type `rel`; an error to show when its settings could not be saved.
pub fn section(ui: &mut egui::Ui, ed: &mut Editor, lib: &Library, roots: &Roots, rel: &str) -> Option<String> {
    ui.add_space(8.0);
    ui.label(RichText::new(tr("Objects along its roads")).strong());
    let a = lib.find(rel)?;
    if !a.from_content {
        ui.label(RichText::new(tr("Rows of objects are given to road types of the content folder (made here, or saved there by the spline editor).")).small().color(pal().text_dim));
        return None;
    }
    let sec = section_of(roots, rel);
    let mut r: TypeRows = ed.road_styles.rows(rel).cloned().unwrap_or_default();
    let before = r.clone();
    let mut remove = None;
    for i in 0..r.rows.len() {
        let name = lib.find(&r.rows[i].object).map(|a| a.name.clone()).unwrap_or_else(|| r.rows[i].object.clone());
        ui.horizontal(|ui| {
            ui.label(Icon::Tree.text(15.0));
            ui.label(RichText::new(crate::ui::short(&name, 36)).strong()).on_hover_text(&r.rows[i].object);
            if r.rows[i].parking {
                ui.label(RichText::new(tr("car parks of a parking lane")).small().color(pal().text_dim));
            }
            if let Some(o) = ed.object_type.clone().filter(|o| !o.eq_ignore_ascii_case(&r.rows[i].object)) {
                if icons::small(ui, Icon::Swap, tr("Use the object chosen in the catalogue for this row")).clicked() {
                    let old = r.rows[i].clone();
                    r.rows[i].object = o;
                    r.retire(&old);
                }
            }
            if icons::small(ui, Icon::Delete, tr("Take the row away (laying the rows on all roads again takes it off them)")).clicked() {
                remove = Some(i);
            }
        });
        let mut x = r.rows[i].clone();
        if row(ui, i, &mut x, &sec) {
            let old = std::mem::replace(&mut r.rows[i], x);
            r.retire(&old);
        }
        ui.label(RichText::new(format!("{} {:.2} m", tr("Across the road type:"), r.rows[i].x)).small().color(pal().text_dim));
        ui.separator();
    }
    if let Some(i) = remove {
        let old = r.rows.remove(i);
        r.retire(&old);
    }
    match ed.object_type.clone() {
        Some(o) => {
            let name = lib.find(&o).map(|a| a.name.clone()).unwrap_or_else(|| o.clone());
            if ui.button(icons::labelled(Icon::Add, &format!("{} {}", tr("Add a row of"), crate::ui::short(&name, 30)))).on_hover_text(tr("A row of the object chosen in the catalogue, beside the right edge of the road type")).clicked() {
                let mut new = TypeRow { object: o, anchor: Anchor::Right, offset: -1.0, ..Default::default() };
                new.x = new.place(&sec).unwrap_or(0.0);
                r.rows.push(new);
            }
        }
        None => {
            ui.label(RichText::new(tr("Pick an object (a tree, a lamp, a bollard) in the Objects tool's catalogue to add a row of it.")).small().color(pal().text_dim));
        }
    }
    ui.label(RichText::new(tr("Laid along the roads of this type built from now on, on each side as the type has it: a mirrored road has them on its other side. Laid on all roads of this type, the rows the type laid before are replaced and rows put on by hand stay.")).small().color(pal().text_dim));
    let mut error = None;
    if r != before {
        ed.road_styles.set_rows(rel, r.clone());
        ed.history.watch_built = ed.road_styles.wants_built();
        if let Err(e) = ed.road_styles.save(&roots.content) {
            error = Some(e.to_string());
        }
    }
    ui.horizontal_wrapped(|ui| {
        let b = ui.add_enabled(ed.doc.is_some() && !r.is_empty(), egui::Button::new(icons::labelled(Icon::Tree, tr("Lay on all roads of this type"))));
        if b.on_hover_text(tr("Lay these rows along every road of this type on the map, in one step: in place of the rows of this type there")).clicked() {
            let (n, objects) = ed.type_rows_to_all(rel);
            ed.toast(format!("{} {objects} ({} {n})", tr("Objects placed:"), tr("rows:")));
        }
        let b = ui.add_enabled(ed.doc.is_some(), egui::Button::new(icons::labelled(Icon::Junction, tr("Rebuild junctions of this type"))));
        if b.on_hover_text(tr("After the road type was changed (its widths, lanes or kerbs): make Tramo's junctions its roads come into again for it as it is now, in one step")).clicked() {
            let n = ed.remake_junctions_of_type(rel);
            if n == 0 {
                ed.toast(tr("No junction of Tramo's has a road of this type"));
            } else {
                ed.toast(format!("{} {n}", tr("Junctions made again:")));
            }
        }
    });
    error
}
