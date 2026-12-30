//! The panel beside the views: what is selected and its numbers, the texture mapping of the
//! selected faces, the texture's properties, the lanes, the height profiles and the
//! spline's own settings. And the menu a right-click in a view opens.

use egui::{Color32, Grid, RichText, Vec2};

use super::files::{surfaces, TexCfg};
use super::{Mode, Season, SplineEditor};
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::sli::edit::{self, Item, Selection};
use crate::sli::{Height, Patchwork, Path as Lane};
use crate::theme::pal;
use crate::ui::{check, section, Action};

fn num(ui: &mut egui::Ui, v: &mut f64, speed: f64, suffix: &str, hint: &str) -> egui::Response {
    ui.add(egui::DragValue::new(v).speed(speed).max_decimals(4).suffix(suffix)).on_hover_text(hint)
}

pub(crate) fn panel(ed: &mut SplineEditor, ui: &mut egui::Ui, roots: Option<&Roots>, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    selection(ed, ui);
    ui.add_space(6.0);
    transform(ed, ui);
    if !edit::faces(&ed.doc, &ed.sel).is_empty() {
        ui.add_space(6.0);
        uv(ed, ui);
    }
    ui.add_space(6.0);
    texture(ed, ui, roots, actions);
    ui.add_space(6.0);
    lanes(ed, ui);
    ui.add_space(6.0);
    crate::ui_road_kinds::section(ed, ui, roots);
    ui.add_space(6.0);
    heights(ed, ui);
    ui.add_space(6.0);
    spline(ed, ui);
}

fn selection(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    section(ui, Icon::SelectAll, tr("Selection"));
    ui.horizontal(|ui| {
        let r = ui.selectable_label(ed.mode == Mode::Verts, trc("vertices", "Corners"));
        if r.on_hover_text(tr("A click picks corners of the cross-section (1); in 3D a corner is the edge it draws along the road")).clicked() {
            ed.set_mode(Mode::Verts);
        }
        let r = ui.selectable_label(ed.mode == Mode::Faces, tr("Faces"));
        if r.on_hover_text(tr("A click picks faces, the strips between two corners (2)")).clicked() {
            ed.set_mode(Mode::Faces);
        }
    });
    check(ui, &mut ed.join, tr("Move joined corners together")).on_hover_text(tr("A corner where two strips meet moves as one, and the lanes and height profiles on what moves go with it. Off: each strip's point alone"));
    ui.horizontal(|ui| {
        check(ui, &mut ed.snap, tr("Snap to grid")).on_hover_text(tr("Dragged corners land on the grid, turns go in 5° steps, scales in 5% (Ctrl while dragging: the other way)"));
        ui.add(egui::DragValue::new(&mut ed.grid).range(0.001..=5.0).clamp_existing_to_range(false).speed(0.005).max_decimals(3).suffix(" m")).on_hover_text(tr("The grid's step"));
    });
    let (mut v, mut f, mut l, mut h) = (0, 0, 0, 0);
    for it in &ed.sel {
        match it {
            Item::Vert(..) => v += 1,
            Item::Face(..) => f += 1,
            Item::Path(_) => l += 1,
            Item::Height(_) => h += 1,
        }
    }
    let text = if ed.sel.is_empty() {
        tr("Nothing selected: click a corner or a face, or draw a box").to_string()
    } else {
        format!("{}: {v} · {}: {f} · {}: {l} · {}: {h}", trc("vertices, after a number", "corners"), tr("faces"), trc("after a number", "lanes"), trc("after a number", "heights"))
    };
    ui.label(RichText::new(text).small().color(pal().text_dim));
    // (the comment the file names the strip with: "Left kerb:")
    let strips: std::collections::BTreeSet<usize> = ed.sel.iter().filter_map(|i| match i {
        Item::Vert(p, _) | Item::Face(p, _) => Some(*p),
        _ => None,
    }).collect();
    if strips.len() == 1 {
        let p = *strips.iter().next().unwrap();
        let name = ed.doc.profiles[p].label().map(str::to_string).unwrap_or_else(|| tr("no name in the file").to_string());
        ui.label(RichText::new(format!("{} {p}: {name}", tr("Strip"))).small().color(pal().text_dim)).on_hover_text(tr("The [profile] the selection is in, named by the comment the file has before it"));
    }
    ui.horizontal_wrapped(|ui| {
        if ui.small_button(tr("All")).on_hover_text(tr("Select every corner or face (Ctrl+A)")).clicked() {
            ed.sel = edit::select_all(&ed.doc, ed.mode == Mode::Faces);
        }
        if ui.add_enabled(!ed.sel.is_empty(), egui::Button::new(tr("Whole strips")).small()).on_hover_text(tr("Grow the selection to the whole strips ([profile]) it touches (L)")).clicked() {
            ed.sel = edit::select_strips(&ed.doc, &ed.sel);
            ed.mode = Mode::Faces;
        }
        if ui.add_enabled(!ed.sel.is_empty(), egui::Button::new(trc("button: untick all", "None")).small()).on_hover_text(tr("Select nothing (Esc)")).clicked() {
            ed.sel.clear();
        }
    });
}

fn transform(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    section(ui, Icon::Move, tr("Edit"));
    let hs = edit::handles(&ed.doc, &ed.sel, ed.join);
    let centre = edit::centre(&ed.doc, &edit::handles(&ed.doc, &ed.sel, false));
    if let Some((cx, ch)) = centre {
        Grid::new("spline_xform").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
            ui.label(tr("Across"));
            let mut x = cx;
            if num(ui, &mut x, 0.01, " m", tr("Where the selection's middle is, metres to the right of the spline's line: typed, the selection moves there")).changed() {
                edit::move_by(&mut ed.doc, &hs, x - cx, 0.0);
            }
            ui.end_row();
            ui.label(tr("Height"));
            let mut h = ch;
            if num(ui, &mut h, 0.01, " m", tr("The selection's middle above the spline's line")).changed() {
                edit::move_by(&mut ed.doc, &hs, 0.0, h - ch);
            }
            ui.end_row();
            // one face: its width and rise
            let fs = edit::faces(&ed.doc, &ed.sel);
            if fs.len() == 1 {
                let (p, i) = *fs.iter().next().unwrap();
                let (a, b) = (ed.doc.profiles[p].pts[i], ed.doc.profiles[p].pts[i + 1]);
                ui.label(tr("Width"));
                let mut w = (b.x - a.x).abs();
                ui.horizontal(|ui| {
                    if num(ui, &mut w, 0.01, " m", tr("The face's width across: its right corner moves, and with \"push\" the road to its right goes along")).changed() {
                        edit::set_width(&mut ed.doc, p, i, w, ed.push);
                    }
                    check(ui, &mut ed.push, tr("push")).on_hover_text(tr("A wider face pushes everything to its right along, a narrower one pulls it in"));
                });
                ui.end_row();
                ui.label(tr("Rise"));
                let mut r = b.h - a.h;
                if num(ui, &mut r, 0.01, " m", tr("How much higher the face's second corner is than its first (a kerb's height, a slope)")).changed() {
                    let hs2 = edit::handles(&ed.doc, &Selection::from([Item::Vert(p, i + 1)]), ed.join);
                    edit::move_by(&mut ed.doc, &hs2, 0.0, a.h + r - b.h);
                }
                ui.end_row();
                let len = ((b.x - a.x).powi(2) + (b.h - a.h).powi(2)).sqrt();
                let slope = if (b.x - a.x).abs() > 1e-6 { format!("{:.1} %", (b.h - a.h) / (b.x - a.x).abs() * 100.0) } else { "∞".into() };
                ui.label(RichText::new(tr("Length · slope")).color(pal().text_dim));
                ui.label(RichText::new(format!("{len:.3} m · {slope}")).color(pal().text_dim));
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            ui.label(trc("verb: rotate", "Turn"));
            ui.add(egui::DragValue::new(&mut ed.turn_by).speed(0.5).range(-360.0..=360.0).clamp_existing_to_range(false).suffix("°")).on_hover_text(tr("The angle the buttons turn by"));
            if icons::small(ui, Icon::RotateLeft, tr("Turn the selection anticlockwise about its middle")).clicked() {
                edit::rotate(&mut ed.doc, &hs, (cx, ch), ed.turn_by.to_radians());
            }
            if icons::small(ui, Icon::Rotate, tr("Turn the selection clockwise about its middle")).clicked() {
                edit::rotate(&mut ed.doc, &hs, (cx, ch), -ed.turn_by.to_radians());
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Scale"));
            ui.add(egui::DragValue::new(&mut ed.scale_by[0]).speed(0.01).range(-100.0..=100.0).clamp_existing_to_range(false).prefix("x ")).on_hover_text(tr("Across"));
            ui.add(egui::DragValue::new(&mut ed.scale_by[1]).speed(0.01).range(-100.0..=100.0).clamp_existing_to_range(false).prefix("h ")).on_hover_text(tr("Up"));
            if ui.small_button(tr("Apply")).on_hover_text(tr("Scale the selection about its middle by these factors")).clicked() {
                edit::scale(&mut ed.doc, &hs, (cx, ch), ed.scale_by[0], ed.scale_by[1]);
            }
        });
    }
    let any = !ed.sel.is_empty();
    let fs = edit::faces(&ed.doc, &ed.sel);
    let end_corner = single_end_corner(ed);
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(any, egui::Button::new(icons::labelled(Icon::Duplicate, tr("Duplicate")))).on_hover_text(tr("A copy of the selection beside it, to its right (Ctrl+D). Lanes are added at the end, so maps keep theirs")).clicked() {
            ed.duplicate(false);
        }
        if ui.add_enabled(any, egui::Button::new(icons::labelled(Icon::Flip, trc("verb", "Mirror")))).on_hover_text(tr("Mirror the selection in place, about its middle (M)")).clicked() {
            ed.mirror_in_place();
        }
        if ui.add_enabled(any, egui::Button::new(icons::labelled(Icon::Swap, tr("Mirror copy")))).on_hover_text(tr("A mirrored copy on the other side of the spline's line: a footway on the left from the one on the right. Its lanes go the other way")).clicked() {
            ed.duplicate(true);
        }
        if ui.add_enabled(!fs.is_empty(), egui::Button::new(icons::labelled(Icon::Split, tr("Split")))).on_hover_text(tr("Halve each selected face with a new corner in its middle (right-click a face to split it where you click)")).clicked() {
            ed.sel = edit::split(&mut ed.doc, &ed.sel);
            ed.set_mode(Mode::Verts);
        }
        if ui.add_enabled(end_corner.is_some(), egui::Button::new(icons::labelled(Icon::Add, tr("Extend")))).on_hover_text(tr("A new face from the selected end corner of a strip, a metre on the way its last face goes")).clicked() && let Some((p, i)) = end_corner && let Some(v) = edit::extend(&mut ed.doc, p, i, 1.0) {
            ed.sel = Selection::from([v]);
        }
        if ui.button(icons::labelled(Icon::AddBox, tr("New face"))).on_hover_text(tr("A new strip of one face, 3 m wide, to the right of everything, with the texture chosen below")).clicked() {
            let t = ed.active_tex.min(ed.doc.textures.len().saturating_sub(1));
            ed.sel = Selection::from([edit::new_face(&mut ed.doc, t, 3.0)]);
            ed.mode = Mode::Faces;
        }
        if ui.add_enabled(any, egui::Button::new(icons::labelled(Icon::Delete, tr("Delete")))).on_hover_text(tr("Take the selection away (Del): a face cuts its strip, a corner joins the faces either side")).clicked() {
            ed.delete();
        }
    });
}

/// The one selected corner when it is a strip's end (to extend from).
fn single_end_corner(ed: &SplineEditor) -> Option<(usize, usize)> {
    let mut vs = ed.sel.iter().filter_map(|i| if let Item::Vert(p, i) = i { Some((*p, *i)) } else { None });
    let (p, i) = vs.next()?;
    if vs.next().is_some() {
        return None;
    }
    let n = ed.doc.profiles.get(p)?.pts.len();
    (i == 0 || i + 1 == n).then_some((p, i))
}

fn uv(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    section(ui, Icon::Texture, tr("Faces UV mapping"));
    let Some((u0, w, v)) = edit::uv_of(&ed.doc, &ed.sel) else { return };
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        if ui.button(trc("put a texture on faces", "Assign")).on_hover_text(tr("Lay the texture evenly over the selected faces by their length, from its start over its width (a stretched mapping evened out)")).clicked() {
            edit::uv_assign(&mut ed.doc, &ed.sel, u0, w);
        }
        if ui.button(tr("Fit")).on_hover_text(tr("The texture once across the selected faces, from 0 to 1")).clicked() {
            edit::uv_fit(&mut ed.doc, &ed.sel);
        }
        if ui.button(Icon::Left.text(15.0)).on_hover_text(tr("Slide the texture to the left by the step")).clicked() {
            edit::uv_shift(&mut ed.doc, &ed.sel, ed.uv_step);
        }
        if ui.button(Icon::Right.text(15.0)).on_hover_text(tr("Slide the texture to the right by the step")).clicked() {
            edit::uv_shift(&mut ed.doc, &ed.sel, -ed.uv_step);
        }
        if ui.button(trc("verb", "Mirror")).on_hover_text(tr("The texture the other way round across the faces")).clicked() {
            edit::uv_mirror(&mut ed.doc, &ed.sel);
        }
    });
    Grid::new("spline_uv").num_columns(2).spacing(Vec2::new(8.0, 4.0)).show(ui, |ui| {
        ui.label(tr("U start"));
        let mut a = u0;
        if num(ui, &mut a, 0.005, "", tr("Where across the texture the faces begin (0 its left edge, 1 its right)")).changed() {
            edit::uv_shift(&mut ed.doc, &ed.sel, a - u0);
        }
        ui.end_row();
        ui.label(tr("U scale"));
        ui.horizontal(|ui| {
            let mut ww = w;
            if num(ui, &mut ww, 0.005, "", tr("How much of the texture lies across the faces (1: once, 2: twice, negative: mirrored)")).changed() {
                edit::uv_set_width(&mut ed.doc, &ed.sel, ww);
                if ed.uv_lock && w.abs() > 1e-9 {
                    edit::uv_set_v(&mut ed.doc, &ed.sel, v * ww / w);
                }
            }
            let lock = if ed.uv_lock { Icon::Lock } else { Icon::Unlock };
            if ui.selectable_label(ed.uv_lock, lock.text(14.0)).on_hover_text(tr("Keep U and V scale in step, so the texture keeps its proportions")).clicked() {
                ed.uv_lock = !ed.uv_lock;
            }
        });
        ui.end_row();
        ui.label(tr("V scale"));
        let mut vv = v;
        if num(ui, &mut vv, 0.002, " /m", tr("How many times the texture repeats per metre along the road (OMSI's fourth value of a [profilepnt])")).changed() {
            edit::uv_set_v(&mut ed.doc, &ed.sel, vv);
            if ed.uv_lock && v.abs() > 1e-9 {
                edit::uv_set_width(&mut ed.doc, &ed.sel, w * vv / v);
            }
        }
        ui.end_row();
        ui.label(tr("Step"));
        ui.add(egui::DragValue::new(&mut ed.uv_step).speed(0.005).range(0.001..=1.0).clamp_existing_to_range(false).max_decimals(3)).on_hover_text(tr("How far the arrows slide the texture"));
        ui.end_row();
    });
    // the faces' textures: scaled by the spline's length or per metre
    let texs: Vec<usize> = edit::faces(&ed.doc, &ed.sel).iter().map(|(p, _)| ed.doc.profiles[*p].tex).filter(|t| *t < ed.doc.textures.len()).collect();
    if let Some(&t0) = texs.first() {
        let mut on = ed.doc.textures[t0].by_length;
        if check(ui, &mut on, tr("Scale texture by length")).on_hover_text(tr("[scaleTexByLength]: the texture runs once over the whole spline, however long (sagging wires), instead of V scale times per metre. It is the texture's, for all its faces")).changed() {
            for t in texs {
                ed.doc.textures[t].by_length = on;
            }
        }
    }
}

fn texture(ed: &mut SplineEditor, ui: &mut egui::Ui, roots: Option<&Roots>, actions: &mut Vec<Action>) {
    section(ui, Icon::Image, tr("Texture properties"));
    let Some(t) = ed.current_tex() else {
        ui.label(RichText::new(tr("No texture: add one in the strip below")).color(pal().text_dim));
        return;
    };
    let sli = ed.path.clone();
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{t}.")).strong());
        let mut name = ed.doc.textures[t].file.clone();
        if ui.add(egui::TextEdit::singleline(&mut name).desired_width(170.0)).on_hover_text(tr("The texture's file as the .sli names it: looked for in the spline's texture folder, then in Texture")).changed() {
            ed.doc.textures[t].file = name;
        }
    });
    let r = ui.button(icons::labelled(Icon::Image, tr("Change main texture…")));
    let r = r.on_hover_text(tr("Another picture for this texture (all its faces): one from the spline's texture folder or any (copied there)"));
    egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        if let Some(p) = super::strip::pick_picture(ed, ui, roots) {
            if let Ok(name) = ed.files.adopt(&p, ed.path.as_deref(), roots) {
                ed.doc.textures[t].file = name;
            }
            ui.close();
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Alpha mode"));
        let cur = ed.doc.textures[t].alpha.unwrap_or(0);
        let names = [tr("No alpha"), trc("verb", "Cut out"), tr("See-through")];
        egui::ComboBox::from_id_salt("spline_alpha")
            .selected_text(*names.get(cur.clamp(0, 2) as usize).unwrap_or(&names[0]))
            .show_ui(ui, |ui| {
                for (k, n) in names.iter().enumerate() {
                    if ui.selectable_label(cur == k as i32, *n).clicked() {
                        let tx = &mut ed.doc.textures[t].v;
                        tx.alpha = if k == 0 && tx.alpha.is_none() { None } else { Some(k as i32) };
                    }
                }
            })
            .response
            .on_hover_text(tr("[matl_alpha]: the picture's alpha cuts holes in the face (a fence) or lets it be seen through (glass); none: solid"));
    });
    let mut on = ed.doc.textures[t].by_length;
    if check(ui, &mut on, tr("Scale texture by length")).on_hover_text(tr("[scaleTexByLength]: the texture runs once over the whole spline, however long, instead of per metre")).changed() {
        ed.doc.textures[t].by_length = on;
    }
    patchwork(ed, ui, t);

    // the texture file's own settings: OMSI 2 reads them from its .cfg
    let name = ed.doc.textures[t].file.clone();
    let key = name.to_lowercase();
    let found = ed.files.cfg(&name, sli.as_deref(), roots);
    ui.add_space(4.0);
    ui.label(RichText::new(tr("In the texture's .cfg (for everything using this picture)")).small().color(pal().text_dim));
    match found {
        None => {
            ui.label(RichText::new(tr("The picture is not found, so its .cfg cannot be set")).small().color(pal().warn));
        }
        Some(saved) => {
            let mut c: TexCfg = ed.extra.cfgs.get(&key).cloned().unwrap_or(saved.clone());
            let before = c.clone();
            ui.horizontal_wrapped(|ui| {
                check(ui, &mut c.moisture, tr("Moisture")).on_hover_text(tr("[moisture]: the surface gets wet and dark in the rain"));
                check(ui, &mut c.puddles, tr("Puddles")).on_hover_text(tr("[puddles]: water stands on it in puddles in the rain"));
            });
            ui.horizontal_wrapped(|ui| {
                check(ui, &mut c.terrain_mapping, tr("Terrain mapping")).on_hover_text(tr("[terrainmapping]: the texture is laid by the map's coordinates, as the ground is, not along the road"));
                check(ui, &mut c.terrain_mapping_alpha, tr("with alpha")).on_hover_text(tr("[terrainmapping_alpha]: terrain mapping with the picture's alpha blending into the ground"));
            });
            ui.horizontal(|ui| {
                ui.label(tr("Surface"));
                let names = surfaces();
                let text = c.surface.and_then(|s| names.get(s.max(0) as usize).copied()).unwrap_or(tr("Not set (asphalt)"));
                egui::ComboBox::from_id_salt("spline_surface")
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        if ui.selectable_label(c.surface.is_none(), tr("Not set (asphalt)")).clicked() {
                            c.surface = None;
                        }
                        for (k, n) in names.iter().enumerate() {
                            if ui.selectable_label(c.surface == Some(k as i32), *n).clicked() {
                                c.surface = Some(k as i32);
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr("[surface]: what the wheels roll on (their sound and grip; the scripts' Axle_SurfaceID)"));
            });
            if c != before {
                if c == saved {
                    ed.extra.cfgs.remove(&key);
                } else {
                    ed.extra.cfgs.insert(key.clone(), c);
                }
            }
            if ed.extra.cfgs.contains_key(&key) {
                ui.label(RichText::new(tr("Written with the next save")).small().color(pal().info));
            }
        }
    }

    // the season pictures, from the folders beside the texture
    ui.add_space(4.0);
    ui.label(RichText::new(tr("Season pictures (folders beside the texture)")).small().color(pal().text_dim));
    ui.horizontal(|ui| {
        for season in [Season::Winter, Season::Snow, Season::Snowfall] {
            ui.vertical(|ui| {
                ui.set_width(84.0);
                let waiting = ed.extra.seasons.get(&(key.clone(), season)).cloned();
                let own = waiting.clone().or_else(|| ed.files.season_own(&name, sli.as_deref(), roots, season));
                let size = Vec2::new(80.0, 52.0);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                match own.as_ref().and_then(|f| ed.pics.get(ui.ctx(), f)) {
                    Some(tid) => {
                        ui.painter().image(tid, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    None => {
                        ui.painter().rect_filled(rect, 2.0, pal().field);
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, tr("summer's"), egui::FontId::proportional(10.0), pal().text_dim);
                    }
                }
                let folder = season.folder().unwrap_or_default();
                let hint = format!("{} {folder}. {}", tr("Choose the picture OMSI shows in this season: it is copied into"), tr("Written with the next save"));
                if ui.small_button(season.label()).on_hover_text(hint).clicked() && let Some(p) = crate::dialogs::FileDialog::new().add_filter(tr("Pictures"), &["bmp", "dds", "png", "jpg", "jpeg", "tga"]).pick_file() {
                    ed.extra.seasons.insert((key.clone(), season), p);
                }
            });
        }
    });

    // openOMSI's own: PBR maps made from the picture
    if let Some(rel) = ed.path.as_ref().and_then(|p| rel_of(p, roots)) {
        ui.add_space(4.0);
        let r = ui.button(icons::labelled(Icon::Layers, tr("PBR settings… (openOMSI only)")));
        if r.on_hover_text(tr("Normal, roughness and shadow maps made from this spline's textures. Only openOMSI draws them; OMSI 2 ignores them")).clicked() {
            actions.push(Action::PbrForSpline(rel));
        }
    }
}

/// `[patchwork_chain]`: the texture cut lengthwise into parts laid in a random order.
fn patchwork(ed: &mut SplineEditor, ui: &mut egui::Ui, t: usize) {
    let tx = &mut ed.doc.textures[t].v;
    let mut on = tx.patchwork.is_some();
    if check(ui, &mut on, tr("Patchwork chain")).on_hover_text(tr("[patchwork_chain]: the picture is cut lengthwise into parts that follow each other along the road in a random order, as the chain's letters allow")).changed() {
        tx.patchwork = on.then(|| Patchwork { len: 5.0, chain: "AABA".into(), weights: "111".into(), invertable: "000".into() });
    }
    if let Some(pw) = &mut tx.patchwork {
        Grid::new("spline_patchwork").num_columns(2).spacing(Vec2::new(8.0, 3.0)).show(ui, |ui| {
            ui.label(tr("Part length"));
            ui.add(egui::DragValue::new(&mut pw.len).speed(0.1).range(0.1..=1000.0).clamp_existing_to_range(false).suffix(" m")).on_hover_text(tr("About how many metres each part takes"));
            ui.end_row();
            ui.label(tr("Chain"));
            ui.add(egui::TextEdit::singleline(&mut pw.chain).desired_width(140.0)).on_hover_text(tr("Letters: part i runs from letter i to letter i+1; parts meet where their letters match"));
            ui.end_row();
            ui.label(tr("Weights"));
            ui.add(egui::TextEdit::singleline(&mut pw.weights).desired_width(140.0)).on_hover_text(tr("One digit per part: how often it is drawn"));
            ui.end_row();
            ui.label(tr("Reversible"));
            ui.add(egui::TextEdit::singleline(&mut pw.invertable).desired_width(140.0)).on_hover_text(tr("One 0 or 1 per part: whether it may also be laid backwards"));
            ui.end_row();
        });
        if !pw.valid() {
            ui.label(RichText::new(tr("OMSI leaves this chain out: it needs one weight and one 0/1 per part (one fewer than letters)")).small().color(pal().warn));
        }
    }
}

fn lanes(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    section(ui, Icon::Route, tr("Lanes (paths)"));
    ui.horizontal(|ui| {
        check(ui, &mut ed.show_paths, tr("Show")).on_hover_text(tr("Show the lanes in the views"));
        if ui.small_button(icons::labelled(Icon::Add, tr("Add lane"))).on_hover_text(tr("A new lane, 3.5 m wide, on the middle of the selection (or the spline's line), standing on the faces there. It is added at the end, so the numbers maps know the others by stay")).clicked() {
            let x = edit::centre(&ed.doc, &edit::handles(&ed.doc, &ed.sel, false)).map(|c| c.0).unwrap_or(0.0);
            add_lane(ed, x);
        }
    });
    let n = ed.doc.paths.len();
    if n == 0 {
        ui.label(RichText::new(tr("No lanes: nothing drives or walks on this spline")).small().color(pal().text_dim));
        return;
    }
    let mut remove = None;
    Grid::new("spline_lanes").num_columns(6).spacing(Vec2::new(4.0, 3.0)).striped(true).show(ui, |ui| {
        for k in 0..n {
            let picked = ed.sel.contains(&Item::Path(k));
            if ui.selectable_label(picked, format!("#{k}")).on_hover_text(tr("Select the lane (its number is how maps and timetables know it)")).clicked() {
                ed.sel = Selection::from([Item::Path(k)]);
            }
            let l = &mut ed.doc.paths[k].v;
            let kinds = [trc("a road type", "Street"), tr("Footway"), tr("Rail")];
            egui::ComboBox::from_id_salt(("lane_kind", k))
                .width(64.0)
                .selected_text(*kinds.get(l.kind.clamp(0, 2) as usize).unwrap_or(&kinds[0]))
                .show_ui(ui, |ui| {
                    for (j, name) in kinds.iter().enumerate() {
                        ui.selectable_value(&mut l.kind, j as i32, *name);
                    }
                })
                .response
                .on_hover_text(tr("Who uses the lane: cars and buses, people, trains and trams"));
            ui.add(egui::DragValue::new(&mut l.x).speed(0.01).max_decimals(3).prefix("x ")).on_hover_text(tr("The lane's middle, metres to the right of the spline's line"));
            ui.add(egui::DragValue::new(&mut l.width).speed(0.01).range(0.0..=50.0).clamp_existing_to_range(false).max_decimals(3).prefix("w ")).on_hover_text(tr("The lane's width"));
            let dirs = ["↑", "↓", "↕"];
            egui::ComboBox::from_id_salt(("lane_dir", k))
                .width(34.0)
                .selected_text(*dirs.get(l.dir.clamp(0, 2) as usize).unwrap_or(&dirs[0]))
                .show_ui(ui, |ui| {
                    for (j, name) in [tr("↑ along the spline"), tr("↓ against it"), tr("↕ both ways")].iter().enumerate() {
                        ui.selectable_value(&mut l.dir, j as i32, *name);
                    }
                })
                .response
                .on_hover_text(tr("Which way the lane is driven or walked"));
            if icons::small(ui, Icon::Delete, tr("Take the lane away (the lanes after it get numbers one lower: maps that use them may need checking)")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
            if picked {
                ui.label("");
                ui.label(RichText::new(tr("height")).small().color(pal().text_dim));
                ui.add(egui::DragValue::new(&mut l.h).speed(0.01).max_decimals(3).suffix(" m")).on_hover_text(tr("How high the lane runs above the spline's line"));
                let mut two = l.extra.is_some();
                if check(ui, &mut two, "path_2").on_hover_text(tr("Written as [path_2], with a sixth value some add-ons use")).changed() {
                    l.extra = if two { Some(0.0) } else { None };
                }
                if let Some(e) = &mut l.extra {
                    ui.add(egui::DragValue::new(e).speed(0.01).max_decimals(4)).on_hover_text(tr("[path_2]'s sixth value"));
                } else {
                    ui.label("");
                }
                ui.end_row();
            }
        }
    });
    if let Some(k) = remove {
        edit::delete(&mut ed.doc, &Selection::from([Item::Path(k)]), false);
        ed.sel = edit::valid(&ed.doc, &ed.sel.iter().filter(|i| **i != Item::Path(k)).copied().collect());
    }
}

/// A new lane at `x`, on the faces there.
fn add_lane(ed: &mut SplineEditor, x: f64) {
    let x = edit::snap(x, ed.grid);
    let h = edit::surface_at(&ed.doc, x);
    ed.doc.paths.push(crate::sli::El::new(Lane { kind: 0, x, h, width: 3.5, dir: 0, extra: None }));
    ed.sel = Selection::from([Item::Path(ed.doc.paths.len() - 1)]);
}

fn heights(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    section(ui, Icon::Profile, tr("Height profiles"));
    ui.horizontal_wrapped(|ui| {
        check(ui, &mut ed.show_heights, tr("Show")).on_hover_text(tr("Show the height profiles in the views (dashed, light blue)"));
        if ui.small_button(icons::labelled(Icon::AutoFix, tr("From the faces"))).on_hover_text(tr("Make the height profiles anew from the top of the faces (walls left out): where vehicles drive and people walk. The ones there are replaced")).clicked() {
            let new = edit::heights_from_faces(&ed.doc);
            ed.doc.heights.clear();
            ed.doc.heights.extend(new.into_iter().map(crate::sli::El::new));
            ed.sel.retain(|i| !matches!(i, Item::Height(_)));
        }
        if ui.small_button(icons::labelled(Icon::Add, tr("Add"))).on_hover_text(tr("A height profile under each selected face (or a flat one 3 m wide)")).clicked() {
            let fs = edit::faces(&ed.doc, &ed.sel);
            let mut new: Vec<Height> = fs.iter().map(|(p, i)| {
                let (a, b) = (ed.doc.profiles[*p].pts[*i], ed.doc.profiles[*p].pts[*i + 1]);
                if a.x <= b.x { Height { x0: a.x, x1: b.x, h0: a.h, h1: b.h } } else { Height { x0: b.x, x1: a.x, h0: b.h, h1: a.h } }
            }).collect();
            if new.is_empty() {
                new.push(Height { x0: -1.5, x1: 1.5, h0: 0.0, h1: 0.0 });
            }
            let first = ed.doc.heights.len();
            ed.doc.heights.extend(new.into_iter().map(crate::sli::El::new));
            ed.sel = (first..ed.doc.heights.len()).map(Item::Height).collect();
        }
    });
    let mut remove = None;
    Grid::new("spline_heights").num_columns(5).spacing(Vec2::new(4.0, 3.0)).striped(true).show(ui, |ui| {
        for k in 0..ed.doc.heights.len() {
            let picked = ed.sel.contains(&Item::Height(k));
            if ui.selectable_label(picked, format!("{k}")).on_hover_text(tr("Select the height profile")).clicked() {
                ed.sel = Selection::from([Item::Height(k)]);
            }
            let h = &mut ed.doc.heights[k].v;
            ui.add(egui::DragValue::new(&mut h.x0).speed(0.01).max_decimals(3)).on_hover_text(tr("Where it starts across"));
            ui.add(egui::DragValue::new(&mut h.x1).speed(0.01).max_decimals(3)).on_hover_text(tr("Where it ends across"));
            ui.add(egui::DragValue::new(&mut h.h0).speed(0.005).max_decimals(3)).on_hover_text(tr("Its height at the start"));
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut h.h1).speed(0.005).max_decimals(3)).on_hover_text(tr("Its height at the end"));
                if icons::small(ui, Icon::Delete, tr("Take it away")).clicked() {
                    remove = Some(k);
                }
            });
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        edit::delete(&mut ed.doc, &Selection::from([Item::Height(k)]), false);
        ed.sel.retain(|i| !matches!(i, Item::Height(_)));
    }
}

fn spline(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    section(ui, Icon::Settings, tr("Spline"));
    let mut cant = ed.doc.half_cant();
    ui.horizontal(|ui| {
        let mut on = cant.is_some();
        if check(ui, &mut on, tr("Half cant width")).on_hover_text(tr("[halfcantwidth]: half the width a cant (superelevation) is measured over; rails use the gauge's half")).changed() {
            cant = on.then_some(cant.unwrap_or(0.75));
            ed.doc.set_setting(true, cant);
        }
        if let Some(mut v) = cant && ui.add(egui::DragValue::new(&mut v).speed(0.005).max_decimals(4).suffix(" m")).changed() {
            ed.doc.set_setting(true, Some(v));
        }
    });
    let mut only = ed.doc.only_editor();
    if check(ui, &mut only, tr("Only in the editor")).on_hover_text(tr("[onlyeditor]: the spline is not drawn in the game (an AI path under a road)")).changed() {
        ed.doc.set_only_editor(only);
    }
    if let Some(mut l) = ed.doc.length() {
        ui.horizontal(|ui| {
            ui.label(tr("Length"));
            if ui.add(egui::DragValue::new(&mut l).speed(0.1).suffix(" m")).on_hover_text(tr("[length] as the file gives it")).changed() {
                ed.doc.set_setting(false, Some(l));
            }
        });
    }
    if !ed.doc.rails.is_empty() {
        ui.label(RichText::new(tr("Rail values ([rail_enh], [third_rail])")).small().color(pal().text_dim));
        for (k, r) in ed.doc.rails.iter_mut().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(if r.third { "third_rail" } else { "rail_enh" }).small().monospace());
                for (j, v) in r.v.vals.iter_mut().enumerate() {
                    ui.push_id((k, j), |ui| {
                        ui.add(egui::DragValue::new(v).speed(0.005).max_decimals(4)).on_hover_text(tr("A value of the block, in the order the file writes them"));
                    });
                }
            });
        }
    }
    if !ed.doc.holes.is_empty() {
        let n: usize = ed.doc.holes.iter().map(|h| h.pts.len()).sum();
        ui.label(RichText::new(format!("{}: {} ({n} {})", tr("Terrain hole outlines"), ed.doc.holes.len(), tr("points"))).small().color(pal().text_dim)).on_hover_text(tr("[terrainholeprofile]: kept as they are (edit them in the Text view)"));
    }
}

/// The menu of a right-click in a view.
pub(crate) fn context_menu(ed: &mut SplineEditor, ui: &mut egui::Ui) {
    let Some((hit, at, _)) = ed.menu_at else {
        ui.close();
        return;
    };
    if let Some(it) = hit && !ed.sel.contains(&it) {
        ed.sel = Selection::from([it]);
    }
    if let Some(Item::Face(p, i)) = hit {
        if ui.button(icons::labelled(Icon::Split, tr("Split the face here"))).on_hover_text(tr("A new corner in the face where you clicked")).clicked() {
            let (a, b) = (ed.doc.profiles[p].pts[i], ed.doc.profiles[p].pts[i + 1]);
            let (dx, dh) = (b.x - a.x, b.h - a.h);
            let t = (((at.0 - a.x) * dx + (at.1 - a.h) * dh) / (dx * dx + dh * dh).max(1e-9)).clamp(0.05, 0.95);
            if let Some(v) = edit::split_at(&mut ed.doc, p, i, t) {
                ed.sel = Selection::from([v]);
                ed.mode = Mode::Verts;
            }
            ui.close();
        }
        if ui.button(tr("Select the whole strip")).on_hover_text(tr("Every face of this [profile] (double-click does it too)")).clicked() {
            ed.sel = edit::select_strips(&ed.doc, &ed.sel);
            ed.mode = Mode::Faces;
            ui.close();
        }
        ui.menu_button(icons::labelled(Icon::Texture, tr("Texture")), |ui| {
            for t in 0..ed.doc.textures.len() {
                if ui.button(format!("{t}. {}", ed.doc.textures[t].name())).on_hover_text(tr("Give this texture to the selected faces")).clicked() {
                    ed.sel = edit::assign_texture(&mut ed.doc, &ed.sel, t);
                    ed.active_tex = t;
                    ui.close();
                }
            }
        });
    }
    let any = !ed.sel.is_empty();
    if any {
        if ui.button(icons::labelled(Icon::Duplicate, tr("Duplicate"))).on_hover_text(tr("A copy beside it, to its right (Ctrl+D)")).clicked() {
            ed.duplicate(false);
            ui.close();
        }
        if ui.button(icons::labelled(Icon::Swap, tr("Mirror copy to the other side"))).on_hover_text(tr("A mirrored copy on the other side of the spline's line")).clicked() {
            ed.duplicate(true);
            ui.close();
        }
        if ui.button(icons::labelled(Icon::Flip, tr("Mirror in place"))).on_hover_text(tr("Mirror about the selection's middle (M)")).clicked() {
            ed.mirror_in_place();
            ui.close();
        }
        if ui.button(icons::labelled(Icon::Delete, tr("Delete"))).on_hover_text(tr("Take the selection away (Del)")).clicked() {
            ed.delete();
            ui.close();
        }
        ui.separator();
    }
    if ui.button(icons::labelled(Icon::Route, tr("Add a lane here"))).on_hover_text(tr("A new lane, 3.5 m wide, where you clicked, on the faces there")).clicked() {
        add_lane(ed, at.0);
        ui.close();
    }
}

/// A file's path as the maps name it (`Splines\...`), when it lies in a content root.
pub(crate) fn rel_of(path: &std::path::Path, roots: Option<&Roots>) -> Option<String> {
    let roots = roots?;
    let norm = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    roots.all().into_iter().find_map(|r| {
        let rr = r.canonicalize().unwrap_or_else(|_| r.to_path_buf());
        norm.strip_prefix(&rr).ok().map(|s| s.to_string_lossy().replace('/', "\\"))
    })
}
