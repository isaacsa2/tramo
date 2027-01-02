//! Dialogs: the texture picker, the controls and the settings.

use super::*;

pub(super) fn texture_picker(ctx: &egui::Context, st: &mut UiState, files: &[String], swatches: &HashMap<String, egui::TextureHandle>, wanted: &mut Vec<String>, actions: &mut Vec<Action>) {
    let Some(search) = &mut st.texture_picker else { return };
    let mut open = true;
    let mut chosen = None;
    let title = match st.texture_pick_for {
        None => tr("Add ground texture"),
        Some((_, false)) => tr("Change the layer's texture"),
        Some((_, true)) => tr("Change the layer's detail texture"),
    };
    egui::Window::new(title).id(egui::Id::new("texture picker")).open(&mut open).collapsible(false).resizable(true).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.set_min_width(470.0);
        ui.horizontal(|ui| {
            ui.label(tr("Search"));
            ui.add(egui::TextEdit::singleline(search).desired_width(f32::INFINITY));
        });
        let q = search.to_lowercase();
        let list: Vec<&String> = files.iter().filter(|f| f.to_lowercase().contains(&q)).collect();
        let cols = 5;
        Frame::new().fill(pal().field).stroke(Stroke::new(1.0, pal().border)).show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(380.0).auto_shrink([false, false]).show_rows(ui, 94.0, list.len().div_ceil(cols), |ui, range| {
                for r in range {
                    ui.horizontal(|ui| {
                        for f in list.iter().skip(r * cols).take(cols) {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(86.0, 90.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, CornerRadius::same(2), pal().hover);
                            }
                            let img = egui::Rect::from_min_size(rect.min + Vec2::new(5.0, 3.0), Vec2::splat(76.0));
                            match swatches.get(&f.to_lowercase()) {
                                Some(h) => {
                                    egui::Image::new((h.id(), img.size())).paint_at(ui, img);
                                }
                                None => wanted.push((*f).clone()),
                            }
                            let name = f.rsplit('\\').next().unwrap_or(f);
                            ui.painter().text(egui::pos2(rect.center().x, rect.max.y - 5.0), egui::Align2::CENTER_CENTER, name.chars().take(14).collect::<String>(), egui::FontId::proportional(10.0), pal().text);
                            if resp.clicked() {
                                chosen = Some((*f).clone());
                            }
                        }
                    });
                }
            });
        });
    });
    if let Some(c) = chosen {
        actions.push(match st.texture_pick_for {
            Some((layer, detail)) => Action::SetGroundTexture(layer, detail, c),
            None => Action::AddGroundTexture(c),
        });
        open = false;
    }
    if !open {
        st.texture_picker = None;
        st.texture_pick_for = None;
    }
}

pub(super) fn controls(ctx: &egui::Context, st: &mut UiState, prefs: &Prefs, actions: &mut Vec<Action>) {
    let mut open = st.help_open;
    egui::Window::new(icons::labelled(Icon::Settings, tr("Settings"))).open(&mut open).collapsible(false).default_height(600.0).default_width(520.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            for (i, name) in [tr("General"), tr("Graphics"), tr("Camera"), tr("Keys"), tr("Mouse")].into_iter().enumerate() {
                if ui.add(egui::Button::new(name).selected(st.settings_tab == i as u8).min_size(Vec2::new(0.0, 24.0))).clicked() {
                    st.settings_tab = i as u8;
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([true, false]).show(ui, |ui| {
        match st.settings_tab {
            0 => settings_general(ui, prefs, actions),
            1 => settings_graphics(ui, prefs, actions),
            2 => camera_tuning(ui, prefs, actions),
            3 => {
        ui.label(RichText::new(tr("Keyboard")).strong().color(pal().accent));
        let preset = crate::controls::Preset::of(&prefs.keys_set, prefs.omsi_controls);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Keys")).color(pal().text_dim));
            for p in crate::controls::Preset::ALL {
                let r = ui.add(egui::Button::new(p.label()).selected(preset == p).min_size(Vec2::new(0.0, 22.0)));
                let h = match p {
                    crate::controls::Preset::Mapper => tr("Tramo's own keys"),
                    crate::controls::Preset::Omsi => tr("G moves the selection, R turns it, N makes a new object, Enter confirms, Del deletes, the tile grid is on Shift+G; the mouse as in OMSI 2's editor too"),
                    crate::controls::Preset::Blender => tr("G moves the selection, Shift+S scales it, X deletes, Tab edits the mesh, Shift+A adds an object, Shift+D duplicates, F3 searches, Numpad 7 looks straight down. W A S D and Q E move the camera as they always do; the mouse as Tramo's own"),
                };
                help(st, &r, h);
                if r.clicked() && preset != p {
                    actions.push(Action::SetKeySet(p));
                }
            }
        });
        ui.label(RichText::new(tr("Click a key, then press the new one (Esc: leave it). A key already in use is taken from its command.")).small().color(pal().text_dim));
        let map = crate::controls::Keymap::of(&prefs.keys, preset);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Find")).color(pal().text_dim));
            ui.add(egui::TextEdit::singleline(&mut st.key_filter).desired_width(160.0).hint_text(tr("a command or a key")));
        });
        let filter = crate::i18n::plain(st.key_filter.trim());
        egui::Grid::new("key bindings").striped(true).num_columns(3).show(ui, |ui| {
            for cmd in crate::controls::ALL {
                let key_text = map.chord(*cmd).map(|k| k.text()).unwrap_or_default();
                if !filter.is_empty() && !crate::i18n::plain(cmd.label()).contains(&filter) && !crate::i18n::plain(&key_text).contains(&filter) {
                    continue;
                }
                ui.label(cmd.label());
                let waiting = st.key_capture == Some(*cmd);
                let text = if waiting { tr("press a key…").to_string() } else { map.chord(*cmd).map(|k| k.text()).unwrap_or_else(|| "-".into()) };
                let also = cmd.also();
                let mut b = ui.add_sized([130.0, 20.0], egui::Button::new(RichText::new(text).monospace()).selected(waiting));
                if !also.is_empty() {
                    b = b.on_hover_text(format!("{} {also}", tr("Also:")));
                }
                if b.clicked() {
                    st.key_capture = if waiting { None } else { Some(*cmd) };
                }
                if icons::small(ui, Icon::Restart, tr("Back to the default key")).clicked() {
                    actions.push(Action::BindKey(*cmd, preset.chord(*cmd)));
                }
                ui.end_row();
            }
        });
        if ui.button(icons::labelled(Icon::Restart, tr("Reset all keys"))).clicked() {
            actions.push(Action::ResetKeys);
        }
        ui.add_space(8.0);
            }
            _ => {
        let rows: &[(&str, &str)] = &[
            (tr("Mouse"), ""),
            (tr("Right button held"), tr("look round; W A S D fly, Q / E down / up, Shift faster, wheel: speed")),
            (tr("Middle drag"), tr("pan")),
            (tr("Alt + left / right / middle drag"), tr("orbit / zoom / pan (as in Unity)")),
            (tr("Left drag on nothing"), tr("select with a box")),
            (tr("Alt + left drag"), tr("orbit round the point under the cursor")),
            (tr("Wheel"), tr("move towards the cursor")),
            (tr("Trackpad"), ""),
            (tr("Two fingers"), tr("pan")),
            (tr("Pinch / twist"), tr("zoom / turn")),
            (tr("Option + two fingers or drag"), tr("orbit round the point under the cursor")),
            (tr("Fixed keys"), ""),
            (tr("Arrow keys"), tr("move over the map (Shift: faster)")),
            ("Ctrl+1…9", tr("go to a saved view (Shift: keep the view there)")),
            (tr("Alt + arrows"), tr("move the selection a grid step (Shift: 10 cm)")),
            (tr("Alt + Page Up / Down"), tr("selection up / down 10 cm (Shift: 1 m)")),
            ("Shift+click", tr("add to / take from the selection")),
            (tr("Shift / Ctrl + drag on empty ground"), tr("select with a box (Shift adds)")),
            (tr("Double-click a road"), tr("select all of it")),
            ("Ctrl+wheel", tr("turn the object")),
            ("Shift+wheel", tr("brush size")),
            ("Esc", tr("stop / deselect")),
        ];
        egui::Grid::new("keys").striped(true).num_columns(2).show(ui, |ui| {
            for (k, v) in rows {
                if v.is_empty() {
                    ui.label(RichText::new(*k).strong().color(pal().accent));
                } else {
                    ui.label(RichText::new(*k).color(pal().text_strong));
                }
                ui.label(*v);
                ui.end_row();
            }
        });

            }
        }
        });
    });
    st.help_open = open;
}

/// The rotation fields' drag steps offered in Settings > General (degrees a pixel).
const ROT_DRAG_STEPS: [f64; 5] = [0.01, 0.05, 0.1, 0.5, 1.0];

/// Settings > General: language, interface size, how the camera and tiles behave.
pub(super) fn settings_general(ui: &mut egui::Ui, prefs: &Prefs, actions: &mut Vec<Action>) {
    ui.label(RichText::new(tr("Interface")).strong().color(pal().accent));
    ui.horizontal(|ui| {
        ui.label(tr("Language"));
        egui::ComboBox::from_id_salt("settings language").selected_text(i18n::LANGUAGES.iter().find(|l| l.lang == i18n::get()).map(|l| l.name).unwrap_or("")).height(420.0).show_ui(ui, |ui| {
            for (i, lg) in i18n::listed().enumerate() {
                if i == i18n::STANDARD.len() {
                    ui.separator();
                }
                if ui.selectable_label(i18n::get() == lg.lang, lg.name).clicked() {
                    actions.push(Action::SetLang(lg.lang));
                }
            }
        });
    });
    ui.horizontal(|ui| {
        ui.label(tr("Theme"));
        theme_choice(ui, actions);
    });
    let mut zoom = ui.ctx().zoom_factor();
    ui.horizontal(|ui| {
        ui.label(tr("Interface size"));
        if ui.add(egui::Slider::new(&mut zoom, 0.6..=2.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0} %", v * 100.0))).drag_stopped() {
            actions.push(Action::SetScale(zoom));
        }
    });
    ui.add_space(8.0);
    ui.label(RichText::new(tr("Camera and mouse")).strong().color(pal().accent));
    let unity = prefs.camera != "map";
    if radio(ui, unity, tr("Unity: right button looks round and W A S D fly, middle pans, Alt orbits")).clicked() {
        actions.push(Action::SetCamera("fly".into()));
    }
    if radio(ui, !unity, tr("Map editor: right button looks round, the wheel zooms to the cursor, drag moves the map")).clicked() {
        actions.push(Action::SetCamera("map".into()));
    }
    let mut omsi = prefs.omsi_controls;
    if crate::theme::tick(ui, &mut omsi, tr("OMSI 2's editor: mouse and keys")).clicked() {
        actions.push(Action::SetOmsiControls(omsi));
    }
    ui.add_space(8.0);
    ui.label(RichText::new(tr("Editing")).strong().color(pal().accent));
    ui.horizontal(|ui| {
        ui.label(tr("Rotation fields, dragged")).on_hover_text(tr("How many degrees an object's rotation changes for each pixel the mouse moves over its X, Y or Z field. Typing a number is always exact."));
        let now = prefs.snap.rot_drag;
        for d in ROT_DRAG_STEPS {
            let r = ui.selectable_label((now - d).abs() < 1e-9, format!("{d}°"));
            let r = if d == crate::install::default_rot_drag() { r.on_hover_text(tr("The default")) } else { r };
            if r.clicked() {
                actions.push(Action::SetRotDrag(d));
            }
        }
    });
    ui.add_space(8.0);
    ui.label(RichText::new(tr("Big maps")).strong().color(pal().accent));
    let mode = tile_mode::TileMode::of(prefs);
    for m in tile_mode::TileMode::ALL {
        if radio(ui, mode == m, m.label()).on_hover_text(m.hint()).clicked() {
            actions.push(Action::SetTileMode(m));
        }
    }
    let mut ask = !prefs.tiles_ask_off;
    if crate::theme::tick(ui, &mut ask, tr("Ask every time a big map is opened")).clicked() {
        actions.push(Action::AskTiles(ask));
    }
    let now = if prefs.stream_tiles == 0 { 100 } else { prefs.stream_tiles };
    ui.add_enabled_ui(mode == tile_mode::TileMode::Region, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Tiles loaded at once"));
            for n in [9u32, 25, 49, 100, 225] {
                if ui.selectable_label(now == n, n.to_string()).clicked() {
                    actions.push(Action::SetStreamTiles(n));
                }
            }
        });
    });
}

/// Settings > Graphics: the graphics API and the quality.
pub(super) fn settings_graphics(ui: &mut egui::Ui, prefs: &Prefs, actions: &mut Vec<Action>) {
    ui.label(RichText::new(tr("Graphics API")).strong().color(pal().accent));
    let now = crate::gpu::Api::of(&prefs.graphics_api);
    for a in crate::gpu::Api::ALL.into_iter().filter(|a| a.here()) {
        let name = if a == crate::gpu::Api::Auto { tr("Auto (the best the system has)") } else { a.label() };
        if radio(ui, now == a, name).clicked() && now != a {
            actions.push(Action::SetGraphicsApi(a));
        }
    }
    ui.label(RichText::new(tr("Takes effect after a restart. If the chosen API cannot start, Tramo falls back to Auto. TRAMO_BACKEND=dx12 sets it for one run.")).small().color(pal().text_dim));
    ui.add_space(8.0);
    ui.label(RichText::new(tr("Quality")).strong().color(pal().accent));
    let q = crate::render::quality::Quality::from_code(&prefs.graphics);
    for c in crate::render::quality::Quality::ALL {
        if radio(ui, q == c, c.label()).clicked() {
            actions.push(Action::SetGraphics(c));
        }
    }
}

/// The camera's speeds and sensitivities (Help > Controls).
pub(super) fn camera_tuning(ui: &mut egui::Ui, prefs: &Prefs, actions: &mut Vec<Action>) {
    ui.label(RichText::new(tr("Camera speed")).strong().color(pal().accent));
    let mut t = prefs.cam_tune;
    let mut changed = false;
    let mut row = |ui: &mut egui::Ui, name: &str, hint: &str, slider: egui::Slider<'_>| {
        ui.label(name);
        let r = ui.add(slider);
        changed |= r.changed();
        r.on_hover_text(hint);
        ui.end_row();
    };
    egui::Grid::new("camera tuning").num_columns(2).show(ui, |ui| {
        row(ui, tr("Flying speed"), tr("Right button held and W A S D (m/s); the wheel changes it meanwhile"), egui::Slider::new(&mut t.fly_speed, 2.0..=2000.0).logarithmic(true).suffix(" m/s"));
        row(ui, tr("Keys over the map"), tr("W A S D and the arrows without the right button"), egui::Slider::new(&mut t.move_speed, 0.1..=5.0).logarithmic(true).suffix("×"));
        row(ui, tr("Shift makes it"), tr("How many times faster the camera is with Shift held"), egui::Slider::new(&mut t.fast, 1.0..=10.0).suffix("×"));
        row(ui, tr("Turning with Q / E"), tr("Degrees a second"), egui::Slider::new(&mut t.turn_speed, 10.0..=360.0).suffix("°/s"));
        row(ui, tr("Looking round"), tr("Sensitivity of the right button"), egui::Slider::new(&mut t.look, 0.1..=3.0).logarithmic(true).suffix("×"));
        row(ui, tr("Orbiting"), tr("Sensitivity of Alt + left button and of the trackpad"), egui::Slider::new(&mut t.orbit, 0.1..=3.0).logarithmic(true).suffix("×"));
        row(ui, tr("Panning"), tr("Sensitivity of the middle button and of dragging the map"), egui::Slider::new(&mut t.pan, 0.1..=3.0).logarithmic(true).suffix("×"));
        row(ui, tr("Zoom (wheel)"), tr("How far one wheel step goes"), egui::Slider::new(&mut t.zoom, 0.1..=3.0).logarithmic(true).suffix("×"));
    });
    changed |= crate::theme::tick(ui, &mut t.invert_look_y, tr("Invert looking up and down")).changed();
    changed |= crate::theme::tick(ui, &mut t.invert_orbit_y, tr("Invert orbiting up and down")).changed();
    changed |= crate::theme::tick(ui, &mut t.invert_wheel, tr("Invert the wheel")).changed();
    changed |= crate::theme::tick(ui, &mut t.accelerate, tr("Flying builds up speed the longer the keys are held")).changed();
    if changed {
        actions.push(Action::SetCamTune(t));
    }
    if ui.button(icons::labelled(Icon::Restart, tr("Reset the camera"))).clicked() {
        actions.push(Action::SetCamTune(Default::default()));
    }
}

/// A row of buttons at the right of a window, one line high (a right-to-left layout opened
/// straight in a window takes all the height there is and stretches the window).
pub fn button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 28.0), Layout::right_to_left(Align::Center), add);
}

/// Ask before something unsaved is lost.
pub fn confirm_unsaved(ctx: &egui::Context, st: &mut UiState, actions: &mut Vec<Action>) {
    if st.confirm.is_none() {
        return;
    }
    let mut decided: Option<bool> = None;
    let mut save = false;
    egui::Window::new(icons::labelled(Icon::Save, tr("Unsaved changes"))).collapsible(false).resizable(true).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.set_min_width(330.0);
        ui.horizontal(|ui| {
            ui.label(Icon::Info.text(28.0).color(pal().accent));
            ui.label(tr("The map has changes that are not saved. Save them first?"));
        });
        ui.separator();
        button_row(ui, |ui| {
            if ui.button(tr("Cancel")).clicked() {
                decided = Some(false);
            }
            if ui.button(tr("Don't save")).clicked() {
                decided = Some(true);
            }
            if ui.button(icons::labelled(Icon::Save, tr("Save"))).clicked() {
                save = true;
                decided = Some(true);
            }
        });
    });
    match decided {
        Some(true) => {
            if let Some(a) = st.confirm.take() {
                // (a save that fails keeps the map open with its changes)
                actions.push(if save { Action::SaveThen(Box::new(a)) } else { Action::Force(Box::new(a)) });
            }
        }
        Some(false) => st.confirm = None,
        None => {}
    }
}
