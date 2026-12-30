//! The panels of a custom shape (`shape`), laid out as OMSI editors' "Custom Shapes": how it
//! is made, how finely it is cut and its export; what a click picks; how its faces' textures
//! lie; its textures' properties and seasons; Fit To Mesh; and its textures along the bottom of
//! the view, as the spline editor's.

use egui::RichText;

use crate::editor::Editor;
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::shape::{CustomShape, Look, UvMap, Vid};
use crate::shape_edit::{Pick, Session};
use crate::theme::pal;
use crate::ui::Action;

#[derive(Clone, Debug, PartialEq)]
pub enum ShapeAction {
    /// A new shape: its outline clicked out on the map.
    New,
    /// A new shape between the picked roads, kerbs or edges.
    FromEdges,
    /// A hole clicked out in the selected shape.
    Hole,
    /// Into the vertex mode of the selected shape, or out of it (Tab).
    ToggleEdit,
    /// A picture added to the textures (given to the picked faces), or made the main one.
    AddTexture,
    MainTexture,
    /// A picture for a season of the texture shown (`Winter`, `WinterSnow`, `WinterSnowfall`).
    Season(&'static str),
    /// The shape's mesh as an `.o3d`.
    ExportO3d,
    /// Its triangles drawn where they lie on the texture (PNG or SVG), to paint a texture over.
    ExportLayout,
    /// The UV test grid as a picture.
    ExportGrid,
    /// The texture mapping shown kept under this name.
    SavePreset(String),
    /// Its vertices let go: an object whose mesh is edited as any other's.
    MakePlain,
}

fn heading(ui: &mut egui::Ui, icon: Icon, text: &str) {
    ui.add_space(8.0);
    ui.label(icons::heading(icon, text));
    ui.add_space(2.0);
}

fn dim(text: &str) -> RichText {
    RichText::new(text).small().color(pal().text_dim)
}

/// The shape changed in the panel: one step of undo for a whole drag of a number.
fn panel_changed(s: &mut Session, before: CustomShape, after: CustomShape, ui: &egui::Ui) {
    let dragging = ui.ctx().dragged_id().is_some();
    if before != after {
        s.panel_change(before, after, dragging);
    } else if !dragging {
        s.panel_drag = false;
    }
}

/// The surfaces OMSI's `[surface]` knows, by number (as a texture's `.cfg` names them).
fn surfaces() -> [&'static str; 8] {
    [
        tr("Asphalt"),
        tr("Concrete"),
        tr("Cobblestones"),
        tr("Dirt"),
        tr("Grass"),
        tr("Gravel"),
        tr("Snow"),
        tr("Deep snow"),
    ]
}

fn make_buttons(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(icons::labelled(Icon::Line, tr("Create shape from edges")))
            .on_hover_text(tr("A shape between the picked roads and splines: one road, its whole width along it; two lines (kerbs, road edges), the space between them; splines joining round an outline, what they close"))
            .clicked()
        {
            actions.push(Action::Shape(ShapeAction::FromEdges));
        }
        if ui
            .button(icons::labelled(Icon::Polygon, tr("Draw shape")))
            .on_hover_text(tr("Click its vertices on the ground or the road, as a lake's shore; the first one again or Enter closes it. Its vertices are then moved, added and taken away, and its texture turned, scaled, moved and mirrored. With Fit To Mesh it lies on the roads and ground under it as you drag it, curves and banking included"))
            .clicked()
        {
            actions.push(Action::Shape(ShapeAction::New));
        }
    });
}

/// The Objects tool's block for a new shape: in sight, with a word on what it is.
pub fn makers(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.add_space(4.0);
    egui::Frame::new().fill(pal().field).stroke(egui::Stroke::new(1.0, pal().widget)).inner_margin(egui::Margin::same(6)).corner_radius(egui::CornerRadius::same(4)).show(ui, |ui| {
        ui.label(icons::heading(Icon::Shapes, tr("Custom shapes")));
        ui.label(dim(tr("A surface of your own (a square, a platform, a pavement, an island): click its outline on the map, or pick roads or kerbs first and make it between them. Its vertices, texture, Flip UV and Fit To Mesh are on the right once it is made")));
        make_buttons(ui, actions);
    });
}

/// The left panel while an outline is clicked out: what the clicks do, how many vertices
/// there are, and the ways to close it, take a vertex back or stop.
pub fn draw_panel(ui: &mut egui::Ui, ed: &mut Editor) {
    let Some(d) = ed.shape_draw.as_ref() else { return };
    let (n, hole) = (d.pts.len(), d.hole_in.is_some());
    ui.label(if hole {
        tr("Click the hole's vertices inside the shape, one after another round it")
    } else {
        tr("Click the shape's vertices on the ground or a road, one after another round it")
    });
    ui.add_space(4.0);
    ui.label(dim(tr("The first vertex clicked again, or Enter, closes the outline. A right click, Esc or Backspace takes the last vertex back")));
    ui.add_space(4.0);
    ui.label(RichText::new(format!("{} {n}", tr("Vertices:"))).strong());
    let mut close = false;
    let mut back = false;
    let mut stop = false;
    ui.horizontal_wrapped(|ui| {
        close = ui.add_enabled(n >= 3, egui::Button::new(icons::labelled(Icon::Check, tr("Close the outline (Enter)")))).on_disabled_hover_text(tr("A shape needs three vertices")).clicked();
        back = ui.add_enabled(n > 0, egui::Button::new(icons::labelled(Icon::Undo, tr("Last vertex back (Esc)")))).clicked();
        stop = ui.button(icons::labelled(Icon::Close, tr("Cancel"))).on_hover_text(tr("Stop drawing: no shape is made")).clicked();
    });
    ui.add_space(8.0);
    ui.label(dim(tr("Then: drag its vertices, Ctrl+click on an edge adds one, Tab when done. Its texture, Flip UV and Fit To Mesh are in the properties on the right")));
    if close {
        ed.finish_shape_draw();
    } else if back {
        ed.shape_draw_back();
    } else if stop {
        ed.shape_draw = None;
    }
}

/// The selected shape's panel (in place of an object's mesh panel), and its textures along
/// the bottom of the view.
pub fn object_panel(ui: &mut egui::Ui, ed: &mut Editor, pics: &mut crate::ui_tex::TexCache, actions: &mut Vec<Action>) {
    let Some(s) = ed.shape.as_mut() else { return };
    heading(ui, Icon::Shapes, tr("Custom shape"));
    make_buttons(ui, actions);
    let before = s.shape().clone();
    let mut sh = before.clone();
    ui.horizontal_wrapped(|ui| {
        ui.label(dim(tr("Mesh resolution (m)")));
        ui.add(egui::DragValue::new(&mut sh.fit.step).range(0.1..=50.0).speed(0.05)).on_hover_text(tr("How finely it is cut to follow a curved or banked surface between its vertices: smaller is closer but more triangles"));
        if ui.button(icons::labelled(Icon::UploadFile, tr("Export to o3d"))).on_hover_text(tr("The shape's mesh as an .o3d, OMSI's own model format, its textures beside it")).clicked() {
            actions.push(Action::Shape(ShapeAction::ExportO3d));
        }
    });
    ui.horizontal_wrapped(|ui| {
        let (label, hint) = if s.editing {
            (tr("Done with the vertices (Tab)"), tr("Back to moving the whole shape"))
        } else {
            (tr("Edit the vertices (Tab)"), tr("Move, add and delete the shape's vertices in the view, cut holes in it"))
        };
        if ui.add(egui::Button::new(icons::labelled(Icon::Edit, label)).fill(if s.editing { pal().accent } else { pal().widget })).on_hover_text(hint).clicked() {
            actions.push(Action::Shape(ShapeAction::ToggleEdit));
        }
        if ui.add_enabled(s.can_undo(), egui::Button::new(Icon::Undo.text(15.0))).on_hover_text(tr("Undo the last change of the shape")).clicked() {
            s.undo();
        }
        if ui.add_enabled(s.can_redo(), egui::Button::new(Icon::Redo.text(15.0))).on_hover_text(tr("Redo the change of the shape")).clicked() {
            s.redo();
        }
    });
    let tris = s.src.model.parts.first().map(|p| p.mesh.faces.len()).unwrap_or(0);
    ui.label(dim(&format!("{} {} · {} {} · {} {}", before.vertex_count(), tr("vertices"), before.rings.len().saturating_sub(1), tr("holes"), tris, tr("triangles"))));
    ui.horizontal(|ui| {
        ui.label(dim(tr("Name")));
        let mut n = s.src.name.clone();
        if ui.add(egui::TextEdit::singleline(&mut n).desired_width(f32::INFINITY)).on_hover_text(tr("The name the object has in the catalogue")).changed() {
            s.src.name = n;
            s.dirty = true;
        }
    });
    pick_ui(ui, s, actions);
    uv_ui(ui, s, &mut sh, actions);
    props_ui(ui, s, &mut sh, actions);
    look_ui(ui, &mut sh);
    export_ui(ui, s, actions);
    fit_ui(ui, &mut sh, s);
    panel_changed(s, before, sh, ui);
    ui.add_space(8.0);
    if ui
        .button(icons::labelled(Icon::Model3d, tr("Turn into a plain mesh")))
        .on_hover_text(tr("Let go of the shape's vertices: the object keeps its mesh as it is now and is edited as any other (Tab, modifiers, UV). The shape cannot be edited as a shape after that"))
        .clicked()
    {
        actions.push(Action::Shape(ShapeAction::MakePlain));
    }
    strip(ui.ctx(), s, pics, actions);
}

/// "Shape selection": what a click on the shape picks (into the vertex mode).
fn pick_ui(ui: &mut egui::Ui, s: &mut Session, actions: &mut Vec<Action>) {
    heading(ui, Icon::Select, tr("Shape selection"));
    let modes = [
        (Pick::Vertices, Icon::Polygon, tr("Vertices"), tr("A click picks a vertex")),
        (Pick::Edges, Icon::Line, tr("Edges"), tr("A click picks an edge (both its ends)")),
        (Pick::Faces, Icon::Shapes, tr("Faces"), tr("A click picks a face: its own texture and mapping are given to it with Assign or a texture of the strip")),
        (Pick::Whole, Icon::SelectAll, tr("Whole mesh"), tr("A click picks every vertex: the whole mesh moves together")),
    ];
    ui.horizontal_wrapped(|ui| {
        for (pick, icon, label, hint) in modes {
            if ui.selectable_label(s.editing && s.pick == pick, icons::labelled(icon, label)).on_hover_text(hint).clicked() {
                if !s.editing {
                    actions.push(Action::Shape(ShapeAction::ToggleEdit));
                }
                s.set_pick(pick);
            }
        }
    });
}

/// "Faces UV mapping": how the texture lies on the picked faces (on the whole shape with none
/// picked), the arrows moving it, the scales, the turn, the presets.
fn uv_ui(ui: &mut egui::Ui, s: &mut Session, sh: &mut CustomShape, actions: &mut Vec<Action>) {
    heading(ui, Icon::Texture, tr("Faces UV mapping"));
    let faces = s.picked_faces();
    ui.label(dim(&if faces.is_empty() { tr("The whole shape (pick faces for their own)").to_string() } else { format!("{} {}", faces.len(), tr("faces picked")) }));
    let mut uv = if faces.is_empty() { sh.uv.clone() } else { faces.first().and_then(|f| sh.style_of(*f)).map_or_else(|| sh.uv.clone(), |st| st.uv.clone()) };
    let was = uv.clone();
    ui.horizontal_wrapped(|ui| {
        let strip_tex = s.strip_pick.filter(|i| *i < sh.textures.len());
        if ui
            .add_enabled(!faces.is_empty(), egui::Button::new(icons::labelled(Icon::Check, tr("Assign"))))
            .on_hover_text(tr("Give the picked faces this mapping and the texture picked in the strip below (or the main one)"))
            .clicked()
        {
            sh.set_face_uv(&faces, &uv);
            sh.set_face_tex(&faces, strip_tex);
        }
        if ui.add_enabled(!faces.is_empty(), egui::Button::new(Icon::Restart.text(15.0))).on_hover_text(tr("The picked faces back to the shape's own texture and mapping")).clicked() {
            sh.clear_faces(&faces);
        }
        let step = 0.125;
        for (icon, d, hint) in [
            (Icon::Left, [-step, 0.0], tr("Move the texture left by an eighth")),
            (Icon::Right, [step, 0.0], tr("Move the texture right by an eighth")),
            (Icon::Up, [0.0, -step], tr("Move the texture up by an eighth")),
            (Icon::Down, [0.0, step], tr("Move the texture down by an eighth")),
        ] {
            if icons::small(ui, icon, hint).clicked() {
                uv.offset = [uv.offset[0] - d[0], uv.offset[1] - d[1]];
            }
        }
    });
    egui::Grid::new("shape uv").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
        ui.label(dim(tr("Scale U, V (m)")));
        ui.horizontal(|ui| {
            let (mut u, mut v) = (uv.scale[0], uv.scale[1]);
            if ui.add(egui::DragValue::new(&mut u).range(0.01..=1000.0).speed(0.02)).on_hover_text(tr("Metres one repeat of the texture covers along U")).changed() {
                uv.set_scale_u(u);
            }
            let lock = if uv.lock { Icon::Lock } else { Icon::Unlock };
            if ui.selectable_label(uv.lock, lock.text(15.0)).on_hover_text(tr("Scale U and V together, keeping their ratio")).clicked() {
                uv.lock = !uv.lock;
            }
            if ui.add(egui::DragValue::new(&mut v).range(0.01..=1000.0).speed(0.02)).on_hover_text(tr("Metres one repeat of the texture covers along V")).changed() {
                uv.set_scale_v(v);
            }
        });
        ui.end_row();
        ui.label("");
        ui.horizontal(|ui| {
            let mut u = uv.scale[0];
            if ui.add(egui::Slider::new(&mut u, 0.1..=20.0).logarithmic(true).show_value(false)).on_hover_text(tr("Metres one repeat of the texture covers along U")).changed() {
                uv.set_scale_u(u);
            }
            let mut v = uv.scale[1];
            if ui.add(egui::Slider::new(&mut v, 0.1..=20.0).logarithmic(true).show_value(false)).on_hover_text(tr("Metres one repeat of the texture covers along V")).changed() {
                uv.set_scale_v(v);
            }
        });
        ui.end_row();
        ui.label(dim(tr("Offset U, V")));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut uv.offset[0]).speed(0.01)).on_hover_text(tr("Moves the texture along U (1 is one repeat)"));
            ui.add(egui::DragValue::new(&mut uv.offset[1]).speed(0.01)).on_hover_text(tr("Moves the texture along V (1 is one repeat)"));
        });
        ui.end_row();
        ui.label(dim(tr("Rotate")));
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut uv.rotate).speed(0.5).suffix("°")).on_hover_text(tr("Turns the texture on the shape"));
            ui.add(egui::Slider::new(&mut uv.rotate, -180.0..=180.0).show_value(false)).on_hover_text(tr("Turns the texture on the shape"));
            if icons::small(ui, Icon::RotateLeft, tr("Turn the texture 90° to the left")).clicked() {
                uv.rotate = (uv.rotate + 90.0 + 180.0).rem_euclid(360.0) - 180.0;
            }
            if icons::small(ui, Icon::Rotate, tr("Turn the texture 90° to the right")).clicked() {
                uv.rotate = (uv.rotate - 90.0 + 180.0).rem_euclid(360.0) - 180.0;
            }
        });
        ui.end_row();
        ui.label(dim("Flip UV"));
        ui.horizontal(|ui| flip_buttons(ui, &mut uv));
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        if ui.button(icons::labelled(Icon::Fit, tr("Fit once"))).on_hover_text(tr("Scale and move the texture so that it covers the shape exactly once (its turn and mirroring kept)")).clicked() {
            let raw: Vec<glam::Vec2> = if faces.is_empty() {
                sh.raw_uvs()
            } else {
                faces.iter().flatten().filter_map(|v| sh.vertex(*v)).map(CustomShape::raw_uv).collect()
            };
            uv.fit(&raw);
        }
        if ui.button(icons::labelled(Icon::Restart, tr("Reset"))).on_hover_text(tr("The texture back to 2 m a repeat, unturned and unmirrored")).clicked() {
            uv = UvMap::default();
        }
    });
    // (the mapping presets: kept for every map)
    ui.horizontal_wrapped(|ui| {
        let names: Vec<String> = s.presets.iter().map(|p| p.0.clone()).collect();
        egui::ComboBox::from_id_salt("shape uv presets")
            .selected_text(if names.is_empty() { tr("No presets").to_string() } else { tr("Load preset").to_string() })
            .show_ui(ui, |ui| {
                for (n, p) in &s.presets {
                    if ui.selectable_label(false, n).on_hover_text(tr("Use this texture mapping")).clicked() {
                        uv = p.clone();
                    }
                }
            })
            .response
            .on_hover_text(tr("Texture mapping presets kept under a name, for every map"));
        ui.add(egui::TextEdit::singleline(&mut s.preset_name).hint_text(tr("Preset name")).desired_width(90.0)).on_hover_text(tr("The name to keep the mapping under"));
        let name = s.preset_name.trim().to_string();
        if ui.add_enabled(!name.is_empty(), egui::Button::new(icons::labelled(Icon::Save, tr("Save preset")))).on_hover_text(tr("Keep this texture mapping under that name (one of the same name is replaced)")).clicked() {
            actions.push(Action::Shape(ShapeAction::SavePreset(name)));
        }
    });
    if uv != was {
        if faces.is_empty() {
            sh.uv = uv;
        } else {
            sh.set_face_uv(&faces, &uv);
        }
    }
}

/// Flip UV: the texture mirrored left to right (U) or top to bottom (V), lit while it is.
fn flip_buttons(ui: &mut egui::Ui, uv: &mut UvMap) {
    ui.toggle_value(&mut uv.mirror[0], icons::labelled(Icon::Flip, tr("Flip U"))).on_hover_text(tr("Flip the texture left to right (mirror along U); again to put it back"));
    ui.toggle_value(&mut uv.mirror[1], icons::labelled(Icon::SwapVert, tr("Flip V"))).on_hover_text(tr("Flip the texture top to bottom (mirror along V); again to put it back"));
}

/// "Texture properties" of the texture shown (the picked faces', else the main one): what OMSI
/// 2's `.cfg` beside it says, its transparency, and its pictures for the seasons and PBR.
fn props_ui(ui: &mut egui::Ui, s: &mut Session, sh: &mut CustomShape, actions: &mut Vec<Action>) {
    heading(ui, Icon::Tune, tr("Texture properties"));
    let target = s.tex_target().filter(|i| *i < sh.textures.len());
    match target {
        Some(i) => {
            let t = &mut sh.textures[i];
            ui.label(dim(&format!("{i}. {}", t.file)));
            ui.horizontal_wrapped(|ui| {
                crate::theme::tick(ui, &mut t.moisture, tr("Moisture")).on_hover_text(tr("It gets wet and shines in the rain ([moisture] in the texture's .cfg)"));
                crate::theme::tick(ui, &mut t.puddles, tr("Puddles")).on_hover_text(tr("Puddles stand on it in the rain ([puddles])"));
                crate::theme::tick(ui, &mut t.terrain_mapping, tr("Terrain mapping")).on_hover_text(tr("The game lays the texture by the world's place, as the ground's, not by the shape's own mapping ([terrainmapping])"));
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(dim(tr("Alpha mode")));
                let modes = [tr("none"), trc("alpha mode", "cut out"), trc("alpha mode", "blended")];
                egui::ComboBox::from_id_salt("shape tex alpha")
                    .selected_text(modes[(t.alpha as usize).min(2)])
                    .show_ui(ui, |ui| {
                        for (k, m) in modes.iter().enumerate() {
                            ui.selectable_value(&mut t.alpha, k as u8, *m);
                        }
                    })
                    .response
                    .on_hover_text(tr("How the picture's transparency is drawn ([matl_alpha]): not at all, cut out where it is clear, or blended"));
                ui.label(dim(tr("Surface mode")));
                let names = surfaces();
                egui::ComboBox::from_id_salt("shape tex surface")
                    .selected_text(t.surface.and_then(|v| names.get(v as usize).copied()).unwrap_or(names[0]))
                    .show_ui(ui, |ui| {
                        for (k, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut t.surface, Some(k as i32), *n);
                        }
                    })
                    .response
                    .on_hover_text(tr("What it is made of for the wheels: their grip and sound ([surface] in the texture's .cfg)"));
            });
        }
        None => {
            ui.label(dim(tr("No texture: the shape shows its look (below). Change main texture, or add one to the strip")));
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(icons::labelled(Icon::Image, tr("Change main texture"))).on_hover_text(tr("Choose a picture or a texture for the whole shape (it is copied beside the object and added to the strip)")).clicked() {
            actions.push(Action::Shape(ShapeAction::MainTexture));
        }
        for (folder, label, hint) in [
            ("Winter", tr("Change winter texture"), tr("The picture the texture shows in winter without snow (in the Winter folder beside it, as OMSI 2 looks for it)")),
            ("WinterSnow", tr("Change snow texture"), tr("The picture the texture shows in winter under snow (the WinterSnow folder)")),
            ("WinterSnowfall", tr("Change winter snowfall texture"), tr("The picture the texture shows while snow falls (the WinterSnowfall folder)")),
        ] {
            let has = target.and_then(|i| sh.textures.get(i)).is_some_and(|t| s.tex_dir.join(folder).join(&t.file).is_file());
            let b = egui::Button::new(icons::labelled(if has { Icon::CheckCircle } else { Icon::Season }, label));
            if ui.add_enabled(target.is_some(), b).on_hover_text(hint).clicked() {
                actions.push(Action::Shape(ShapeAction::Season(folder)));
            }
        }
        if ui.add_enabled(target.is_some(), egui::Button::new(icons::labelled(Icon::Layers, tr("PBR settings")))).on_hover_text(tr("openOMSI's PBR maps of the object's textures (normal, roughness and metal), made from the pictures")).clicked() {
            actions.push(Action::PbrMaker);
        }
    });
}

/// What the shape shows where it has no texture: the rainbow, or the UV grid.
fn look_ui(ui: &mut egui::Ui, sh: &mut CustomShape) {
    ui.horizontal_wrapped(|ui| {
        ui.label(dim(tr("Without a texture")));
        ui.selectable_value(&mut sh.look, Look::Rainbow, tr("rainbow")).on_hover_text(tr("Rainbow bands along U: where the shape narrows or stretches they squeeze or fan out, so the mapping shows at a glance"));
        ui.selectable_value(&mut sh.look, Look::Grid, tr("UV grid")).on_hover_text(tr("No texture: the UV grid, whose named cells show how a texture would lie"));
        if sh.look == Look::Grid {
            size_combo(ui, "shape grid size", &mut sh.grid, tr("The UV grid's picture, pixels a side: cells A1 to H8, A1 to P16 from 2048"));
        }
    });
    ui.horizontal_wrapped(|ui| {
        crate::theme::tick(ui, &mut sh.surface, tr("Part of the road")).on_hover_text(tr("A surface as a junction's plate ([surface]): buses roll on it, and it is drawn over the road it lies on instead of flickering with it. Off for a shape that stands up (a wall, a sign)"));
        crate::theme::tick(ui, &mut sh.two_sided, tr("Two-sided")).on_hover_text(tr("Seen from below as well (OMSI draws only the front of a face)"));
    });
}

/// A power-of-two size picked from `uv_grid::SIZES`.
fn size_combo(ui: &mut egui::Ui, id: &str, v: &mut u32, hint: &str) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(format!("{} px", crate::uv_grid::size_of(*v)))
        .show_ui(ui, |ui| {
            for s in crate::uv_grid::SIZES {
                ui.selectable_value(v, s, format!("{s} px"));
            }
        })
        .response
        .on_hover_text(hint);
}

/// Blender's Export UV Layout: the shape's triangles drawn where they lie on the texture, to
/// paint a texture over; and the grid itself.
fn export_ui(ui: &mut egui::Ui, s: &mut Session, actions: &mut Vec<Action>) {
    heading(ui, Icon::UploadFile, tr("UV layout"));
    ui.horizontal_wrapped(|ui| {
        size_combo(ui, "shape layout size", &mut s.export_size, tr("The size of the pictures exported, pixels a side"));
        crate::theme::tick(ui, &mut s.export_over, tr("Over the grid")).on_hover_text(tr("The layout drawn over the UV grid, else on a clear ground"));
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(icons::labelled(Icon::UploadFile, tr("Export UV layout…")))
            .on_hover_text(tr("The shape's triangles drawn where they lie on the texture, as PNG or SVG: paint a texture over it in any image editor and add it back (Fit once first makes the shape cover the picture once)"))
            .clicked()
        {
            actions.push(Action::Shape(ShapeAction::ExportLayout));
        }
        if ui.button(icons::labelled(Icon::Image, tr("Export UV grid…"))).on_hover_text(tr("The UV grid itself as a PNG picture")).clicked() {
            actions.push(Action::Shape(ShapeAction::ExportGrid));
        }
    });
}

/// "Fit shape": Fit To Mesh.
fn fit_ui(ui: &mut egui::Ui, sh: &mut CustomShape, s: &mut Session) {
    heading(ui, Icon::Ground, tr("Fit shape"));
    ui.horizontal_wrapped(|ui| {
        ui.toggle_value(&mut sh.fit.on, icons::labelled(Icon::Snap, tr("Fit To Mesh"))).on_hover_text(tr("While on, the shape lies on what is under it: roads and splines (their height, gradient and banking), objects, else the ground. It is laid again as you drag it or its vertices"));
        if ui.add_enabled(sh.fit.on, egui::Button::new(icons::labelled(Icon::Ground, tr("Lay it now")))).on_hover_text(tr("Lay the shape on what is under it again (after the road under it has changed)")).clicked() {
            s.cover_stale = true;
            s.changed();
        }
    });
    ui.add_enabled_ui(sh.fit.on, |ui| {
        ui.horizontal(|ui| {
            ui.label(dim(tr("Above it (m)")));
            ui.add(egui::DragValue::new(&mut sh.fit.offset).range(-1.0..=5.0).speed(0.005)).on_hover_text(tr("How far above the surface it lies, so the two do not flicker through each other"));
        });
    });
}

/// The shape's textures along the bottom of the view, numbered: a click picks one and gives it
/// to the picked faces (with none picked, makes it the main one); Add new, and take away.
fn strip(ctx: &egui::Context, s: &mut Session, pics: &mut crate::ui_tex::TexCache, actions: &mut Vec<Action>) {
    const CARD: egui::Vec2 = egui::vec2(86.0, 92.0);
    egui::Area::new(egui::Id::new("shape textures strip")).anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -34.0)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                let n = s.shape().textures.len();
                let main = s.shape().main;
                let faces = !s.faces.is_empty();
                egui::ScrollArea::horizontal().id_salt("shape strip scroll").max_width(640.0).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if n == 0 {
                            ui.label(dim(tr("No textures: add one")));
                        }
                        for i in 0..n {
                            let file = s.shape().textures[i].file.clone();
                            let (rect, resp) = ui.allocate_exact_size(CARD, egui::Sense::click());
                            let p = ui.painter_at(rect);
                            let picked = s.strip_pick == Some(i);
                            p.rect_filled(rect, 3.0, if picked { pal().selection.gamma_multiply(0.6) } else { pal().field });
                            let img = egui::Rect::from_min_size(rect.min + egui::vec2(5.0, 4.0), egui::vec2(CARD.x - 10.0, 56.0));
                            match pics.get(ctx, &s.tex_dir.join(&file)) {
                                Some(t) => {
                                    p.image(t, img, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                                }
                                None => {
                                    p.rect_filled(img, 2.0, pal().widget);
                                }
                            }
                            if main == Some(i) {
                                p.rect_stroke(img, 2.0, egui::Stroke::new(2.0, pal().accent), egui::StrokeKind::Outside);
                            }
                            let mut job = egui::text::LayoutJob::simple(format!("{}. {file}", i + 1), egui::FontId::proportional(11.0), pal().text, CARD.x - 6.0);
                            job.wrap.max_rows = 2;
                            job.wrap.break_anywhere = true;
                            let galley = ui.fonts_mut(|f| f.layout_job(job));
                            p.galley(egui::pos2(rect.left() + 3.0, img.bottom() + 3.0), galley, pal().text);
                            let hint = if faces { tr("Click: give it to the picked faces") } else { tr("Click: the whole shape wears it (the main texture)") };
                            if resp.on_hover_text(format!("{}. {file}\n{hint}", i + 1)).clicked() {
                                s.strip_pick = Some(i);
                                s.give_texture(Some(i));
                            }
                        }
                    });
                });
                ui.vertical(|ui| {
                    ui.label(dim(tr("Textures")));
                    if ui.button(icons::labelled(Icon::Add, tr("Add new"))).on_hover_text(tr("Add a picture or a texture to the shape's textures (it is copied beside the object); the picked faces get it")).clicked() {
                        actions.push(Action::Shape(ShapeAction::AddTexture));
                    }
                    let pick = s.strip_pick.filter(|i| *i < n);
                    if ui.add_enabled(pick.is_some(), egui::Button::new(Icon::Delete.text(15.0))).on_hover_text(tr("Take the picked texture away: what wore it wears the main texture")).clicked()
                        && let Some(i) = pick
                    {
                        s.apply(|sh, _| sh.remove_texture(i));
                        s.strip_pick = None;
                    }
                });
            });
        });
    });
}

/// The vertex mode's panel (the left one): how the mouse works, the selected vertices, the
/// holes.
pub fn edit_panel(ui: &mut egui::Ui, ed: &mut Editor, actions: &mut Vec<Action>) {
    let Some(s) = ed.shape.as_mut() else { return };
    ui.label(dim(tr("Click a vertex to pick it and drag it; Shift+click adds, a double click picks its whole outline or hole, a click on an edge both its ends, a drag on the ground a box. Ctrl+click on an edge puts a vertex in there, inside the shape a vertex for a relief, outside it a vertex of the outline. Delete removes, Tab or Esc: done")));
    ui.horizontal_wrapped(|ui| {
        if ui.button(icons::labelled(Icon::Check, tr("Done (Tab)"))).on_hover_text(tr("Leave the vertex mode")).clicked() {
            actions.push(Action::Shape(ShapeAction::ToggleEdit));
        }
        if ui.add_enabled(s.can_undo(), egui::Button::new(Icon::Undo.text(15.0))).on_hover_text(tr("Undo (Ctrl+Z)")).clicked() {
            s.undo();
        }
        if ui.add_enabled(s.can_redo(), egui::Button::new(Icon::Redo.text(15.0))).on_hover_text(tr("Redo (Ctrl+Y)")).clicked() {
            s.redo();
        }
    });
    pick_ui(ui, s, actions);
    heading(ui, Icon::Polygon, tr("Vertices"));
    let has_sel = !s.sel.is_empty();
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(has_sel, egui::Button::new(icons::labelled(Icon::Add, tr("Insert after")))).on_hover_text(tr("A vertex after each picked one of the outline or a hole, halfway to the next (I)")).clicked() {
            s.insert_after_selected();
        }
        if ui.add_enabled(has_sel, egui::Button::new(icons::labelled(Icon::Delete, tr("Delete")))).on_hover_text(tr("Take the picked vertices away; the outline keeps three, a hole left with fewer goes (Delete)")).clicked() {
            s.delete_selected();
        }
        if ui.button(icons::labelled(Icon::SelectAll, tr("All"))).on_hover_text(tr("Pick every vertex, or none if all are picked (A)")).clicked() {
            select_all(s);
        }
    });
    position_ui(ui, s);
    heading(ui, Icon::Layers, tr("Outline and holes"));
    let rings = s.shape().rings.len();
    for r in 0..rings {
        let n = s.shape().rings[r].len();
        ui.horizontal(|ui| {
            let on = !s.sel.is_empty() && s.sel.len() == n && s.sel.iter().all(|v| matches!(v, Vid::Ring(q, _) if *q == r));
            let label = if r == 0 { format!("{} · {n} {}", tr("Outline"), tr("vertices")) } else { format!("{} {r} · {n} {}", tr("Hole"), tr("vertices")) };
            if ui.selectable_label(on, label).on_hover_text(tr("Pick its vertices")).clicked() {
                s.select_ring(r);
            }
            if r > 0 && icons::small(ui, Icon::Delete, tr("Fill the hole again")).clicked() {
                s.remove_hole(r);
            }
        });
    }
    let inner = s.shape().inner.len();
    if inner > 0 && ui.selectable_label(false, format!("{} · {inner}", tr("Relief vertices inside"))).on_hover_text(tr("Pick the vertices inside the shape")).clicked() {
        s.select_inner();
    }
    if ui.button(icons::labelled(Icon::Add, tr("Cut a hole…"))).on_hover_text(tr("Click the hole's vertices inside the shape; the first one again or Enter closes it")).clicked() {
        actions.push(Action::Shape(ShapeAction::Hole));
    }
}

/// Every vertex picked, or none if all are.
pub fn select_all(s: &mut Session) {
    let all: std::collections::BTreeSet<_> = s.shape().vertices().map(|(id, _)| id).collect();
    s.sel = if s.sel == all { Default::default() } else { all };
}

/// Where the picked vertices are (the world's metres): typed numbers move them all.
fn position_ui(ui: &mut egui::Ui, s: &mut Session) {
    let Some(c) = s.sel_world() else {
        ui.label(dim(tr("No vertex picked")));
        return;
    };
    let one = s.sel.len() == 1;
    ui.label(dim(if one { tr("Vertex (world, m)") } else { tr("Middle of the picked vertices (world, m)") }));
    let mut p = c;
    let fit = s.shape().fit.on;
    ui.horizontal(|ui| {
        for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
            ui.label(dim(axis));
            let hint = if k == 2 && fit { tr("Height; with Fit To Mesh on it is laid on the surface again") } else { tr("Type a place to move the picked vertices there") };
            ui.add(egui::DragValue::new(&mut p[k]).speed(0.02).max_decimals(3)).on_hover_text(hint);
        }
    });
    let d = p - c;
    if d.length_squared() > 1e-12 {
        let inv = s.place.inverse();
        let local = (inv.transform_point3(c + d) - inv.transform_point3(c)).as_vec3();
        let before = s.shape().clone();
        let mut after = before.clone();
        for id in &s.sel {
            if let Some(q) = after.vertex_mut(*id) {
                *q += local;
            }
        }
        panel_changed(s, before, after, ui);
    }
}
