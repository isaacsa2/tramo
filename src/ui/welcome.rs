//! The start page: the maps to open and a new one.

use super::*;

pub fn welcome(root: &mut egui::Ui, st: &mut UiState, prefs: &Prefs, omsi: Option<&std::path::Path>, actions: &mut Vec<Action>) {
    egui::Panel::top("menu").frame(Frame::new().fill(pal().bar).inner_margin(Margin::symmetric(6, 2))).show(root, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(tr("File", "Файл"), |ui| {
                if menu_item(ui, Icon::NewFile, tr("New map…", "Новая карта…"), "", omsi.is_some()) {
                    st.new_map = Some(Default::default());
                }
                if menu_item(ui, Icon::Open, tr("Open map…", "Открыть карту…"), "", omsi.is_some()) {
                    actions.push(Action::OpenDialog);
                }
                ui.separator();
                if menu_item(ui, Icon::Import, tr("Import assets…", "Импорт ассетов…"), "", omsi.is_some()) {
                    actions.push(Action::Import);
                }
                if menu_item(ui, Icon::People, tr("Multiplayer…", "Совместная правка…"), "", omsi.is_some()) {
                    actions.push(Action::Multiplayer);
                }
                ui.separator();
                if menu_item(ui, Icon::Settings, tr("Settings…", "Настройки…"), &crate::controls::key_text(crate::controls::Cmd::Settings), true) {
                    st.help_open = true;
                }
                if menu_item(ui, Icon::Folder, tr("OMSI 2 folder…", "Папка OMSI 2…"), "", true) {
                    actions.push(Action::ChooseOmsi);
                }
                ui.separator();
                if menu_item(ui, Icon::Logout, tr("Quit", "Выход"), "", true) {
                    actions.push(Action::Quit);
                }
            });
            ui.menu_button(tr("View", "Вид"), |ui| lang_menu(ui, actions));
            ui.menu_button(tr("Help", "Справка"), |ui| {
                if menu_item(ui, Icon::Update, tr("Updates…", "Обновления…"), "", true) {
                    actions.push(Action::Updates);
                }
                if menu_item(ui, Icon::Info, tr("About Tramo", "О программе"), "", true) {
                    st.about_open = true;
                }
            });
        });
    });
    egui::Panel::bottom("status").exact_size(24.0).frame(Frame::new().fill(pal().bar).inner_margin(Margin::symmetric(8, 3))).show(root, |ui| {
        ui.horizontal(|ui| {
            match omsi {
                Some(p) => ui.label(RichText::new(format!("OMSI 2: {}", p.display())).small().color(pal().text_dim)),
                None => ui.label(RichText::new(tr("OMSI 2 not found", "OMSI 2 не найдена")).small().color(pal().warn)),
            };
        });
    });
    // (the settings open here too, before any map is chosen)
    controls(&root.ctx().clone(), st, prefs, actions);
    egui::CentralPanel::default().frame(Frame::new().fill(pal().backdrop)).show(root, |ui| {
        // (on a phone one thing under the other, and the whole of it scrolls)
        let width = (ui.available_width() - 24.0).min(780.0);
        let narrow = width < 700.0;
        egui::ScrollArea::vertical().id_salt("welcome").auto_shrink([false, false]).show(ui, |ui| ui.vertical_centered(|ui| {
            ui.add_space((ui.ctx().content_rect().height() * 0.5 - 290.0).max(12.0));
            Frame::new().fill(pal().panel).stroke(Stroke::new(1.0, pal().border)).corner_radius(CornerRadius::same(12)).shadow(ui.visuals().window_shadow).show(ui, |ui| {
                ui.set_width(width);
                Frame::new().fill(pal().header).corner_radius(CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 }).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add(egui::Image::new((logo(ui.ctx()).id(), Vec2::splat(44.0))));
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Tramo").size(20.0).strong().color(pal().text_strong));
                            ui.label(RichText::new(format!("{} · v{}", tr("Map editor for openOMSI", "Редактор карт для openOMSI"), env!("CARGO_PKG_VERSION"))).small().color(pal().text_dim));
                        });
                    });
                });
                Frame::new().inner_margin(Margin::same(18)).show(ui, |ui| {
                    if omsi.is_none() {
                        ui.label(tr("Tramo builds maps from the content of an installed OMSI 2. Choose its folder (the one with Omsi.exe, maps and Vehicles).", "Tramo строит карты из контента установленной OMSI 2. Укажите её папку (где лежат Omsi.exe, maps и Vehicles)."));
                        ui.add_space(8.0);
                        if cfg!(target_os = "android") {
                            ui.label(tr("Copy the whole folder to here, then open Tramo again:", "Скопируйте всю папку сюда и откройте Tramo снова:"));
                            ui.label(RichText::new(crate::install::content_dir().join("OMSI 2").to_string_lossy()).monospace().color(pal().text_strong));
                            return;
                        }
                        if ui.button(icons::labelled(Icon::Open, tr("Choose OMSI 2 folder…", "Выбрать папку OMSI 2…"))).clicked() {
                            actions.push(Action::ChooseOmsi);
                        }
                        return;
                    }
                    let parts = |ui: &mut egui::Ui| {
                        // the maps
                        ui.vertical(|ui| {
                            ui.set_width(if narrow { ui.available_width() } else { 490.0 });
                            ui.label(RichText::new(tr("Maps", "Карты")).strong().color(pal().text_strong));
                            ui.add_space(2.0);
                            Frame::new().fill(pal().field).stroke(Stroke::new(1.0, pal().border)).corner_radius(CornerRadius::same(8)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                egui::ScrollArea::vertical().min_scrolled_height(if narrow { 220.0 } else { 340.0 }).max_height(if narrow { 220.0 } else { 340.0 }).auto_shrink([false, false]).show(ui, |ui| {
                                    // a recent map of the installation that was since saved opens
                                    // as its copy in the content folder, so it is listed once
                                    let folder_of = |p: &std::path::Path| p.parent().and_then(|d| d.file_name()).map(|f| f.to_string_lossy().to_lowercase());
                                    let mut recent: Vec<PathBuf> = Vec::new();
                                    for p in prefs.recent.iter().map(PathBuf::from).filter(|p| p.is_file()) {
                                        let p = st.maps.iter().find(|m| m.in_content && folder_of(&m.cfg) == folder_of(&p) && !p.starts_with(m.cfg.parent().unwrap_or(&m.cfg))).map(|m| m.cfg.clone()).unwrap_or(p);
                                        if !recent.contains(&p) {
                                            recent.push(p);
                                        }
                                    }
                                    let mut rows: Vec<(String, PathBuf, &str)> = Vec::new();
                                    for p in &recent {
                                        let name = st.maps.iter().find(|m| m.cfg == *p).map(|m| m.name.clone()).unwrap_or_else(|| p.parent().and_then(|d| d.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default());
                                        let kind = match st.maps.iter().find(|m| m.cfg == *p) {
                                            Some(m) if !m.in_content => tr("recent · OMSI 2", "недавняя · OMSI 2"),
                                            _ => tr("recent", "недавняя"),
                                        };
                                        rows.push((name, p.clone(), kind));
                                    }
                                    for m in &st.maps {
                                        if recent.contains(&m.cfg) {
                                            continue;
                                        }
                                        rows.push((m.name.clone(), m.cfg.clone(), if m.in_content { tr("content folder", "папка контента") } else { tr("OMSI 2 (saved as copy)", "OMSI 2 (сохр. копией)") }));
                                    }
                                    // (one picture read a frame: the list shows at once)
                                    let mut read_one = false;
                                    for (i, (name, cfg, kind)) in rows.iter().enumerate() {
                                        let on = st.welcome_pick.as_ref() == Some(cfg);
                                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
                                        let fill = pal().row_fill(on, resp.hovered(), i % 2 == 1);
                                        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
                                        let pic = egui::Rect::from_min_size(rect.min + Vec2::new(6.0, 5.0), Vec2::new(70.0, 44.0));
                                        if !st.welcome_pictures.contains_key(cfg) && !read_one && ui.is_rect_visible(rect) {
                                            read_one = true;
                                            let tex = cfg.parent().and_then(|d| image::open(d.join("picture.jpg")).ok()).map(|img| {
                                                let img = img.thumbnail(160, 100).to_rgba8();
                                                let ci = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                                                ui.ctx().load_texture(format!("welcome {}", cfg.display()), ci, egui::TextureOptions::LINEAR)
                                            });
                                            st.welcome_pictures.insert(cfg.clone(), tex);
                                            ui.ctx().request_repaint();
                                        }
                                        match st.welcome_pictures.get(cfg) {
                                            Some(Some(t)) => {
                                                // (cut to the box's shape, not squeezed)
                                                let [w, h] = t.size().map(|v| v as f32);
                                                let (bw, bh) = (pic.width(), pic.height());
                                                let uv = if w / h > bw / bh {
                                                    let f = (bw / bh) / (w / h);
                                                    egui::Rect::from_min_max(egui::pos2(0.5 - f / 2.0, 0.0), egui::pos2(0.5 + f / 2.0, 1.0))
                                                } else {
                                                    let f = (w / h) / (bw / bh);
                                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.5 - f / 2.0), egui::pos2(1.0, 0.5 + f / 2.0))
                                                };
                                                ui.painter().image(t.id(), pic, uv, Color32::WHITE);
                                            }
                                            _ => {
                                                ui.painter().rect_filled(pic, CornerRadius::same(2), pal().thumb);
                                                icons::paint(ui.painter(), Icon::Map, pic.center(), 22.0, pal().text_dim);
                                            }
                                        }
                                        ui.painter().text(egui::pos2(pic.right() + 10.0, rect.top() + 18.0), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(14.0), pal().row_text(on));
                                        let folder = cfg.parent().and_then(|d| d.file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                                        ui.painter().text(egui::pos2(pic.right() + 10.0, rect.top() + 37.0), egui::Align2::LEFT_CENTER, format!("{kind} · {folder}"), egui::FontId::proportional(11.0), pal().text_dim);
                                        resp.clone().on_hover_text(cfg.display().to_string());
                                        if resp.clicked() {
                                            st.welcome_pick = Some(cfg.clone());
                                        }
                                        if resp.double_clicked() {
                                            actions.push(Action::Open(cfg.clone()));
                                        }
                                        let in_content = st.maps.iter().any(|m| m.cfg == *cfg && m.in_content);
                                        resp.context_menu(|ui| {
                                            if ui.button(icons::labelled(Icon::Open, tr("Open", "Открыть"))).clicked() {
                                                actions.push(Action::Open(cfg.clone()));
                                                ui.close();
                                            }
                                            if ui.button(icons::labelled(Icon::Copy, tr("Make a copy", "Сделать копию"))).on_hover_text(tr("A copy of the map in the content folder under a new name, to try something out", "Копия карты в папке контента под новым именем, чтобы что-то попробовать")).clicked() {
                                                actions.push(Action::CopyMap(cfg.clone()));
                                                ui.close();
                                            }
                                            if ui.button(icons::labelled(Icon::Search, tr("Show in the file manager", "Показать в файловом менеджере"))).clicked() {
                                                actions.push(Action::RevealMap(cfg.clone()));
                                                ui.close();
                                            }
                                            if in_content {
                                                ui.separator();
                                                if ui.button(icons::labelled(Icon::Delete, tr("Move to Tramo's bin", "Убрать в корзину Tramo"))).on_hover_text(tr("Its folder goes into openMapper\\bin in the content folder, from where it can be put back by hand", "Её папка переносится в openMapper\\bin в папке контента, откуда её можно вернуть вручную")).clicked() {
                                                    actions.push(Action::BinMap(cfg.clone()));
                                                    ui.close();
                                                }
                                            }
                                        });
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal_top(|ui| {
                                let open = st.welcome_pick.clone();
                                let r = ui.add_enabled(open.is_some(), egui::Button::new(icons::labelled(Icon::Open, tr("Open", "Открыть"))).min_size(Vec2::new(96.0, 26.0)));
                                let enter = open.is_some() && st.new_map.is_none() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if let (Some(p), true) = (open, r.clicked() || enter) {
                                    actions.push(Action::Open(p));
                                }
                                ui.add(egui::Label::new(RichText::new(tr("Double-click a map to open it. Maps of OMSI 2 are saved as a copy into openOMSI's content folder; the original stays untouched.", "Двойной клик: открыть карту. Карты OMSI 2 сохраняются копией в папку контента openOMSI; оригинал не меняется.")).small().color(pal().text_dim)).wrap());
                            });
                        });
                        ui.add_space(12.0);
                        // the actions: a new map first (the one way in that needs nothing yet),
                        // then the first steps, as a sequence, and the theme
                        ui.vertical(|ui| {
                            ui.add_space(22.0);
                            let w = Vec2::new(ui.available_width(), 32.0);
                            // (the accent's own button, the one thing on the card in colour)
                            let new = ui.scope(|ui| {
                                ui.visuals_mut().override_text_color = Some(theme::ink_on(pal().accent));
                                ui.add(egui::Button::new(icons::labelled(Icon::NewFile, tr("New map…", "Новая карта…"))).fill(pal().accent).min_size(w))
                            });
                            if new.inner.clicked() {
                                st.new_map = Some(Default::default());
                            }
                            let w = Vec2::new(ui.available_width(), 28.0);
                            if ui.add(egui::Button::new(icons::labelled(Icon::Open, tr("Open map…", "Открыть карту…"))).min_size(w)).on_hover_text(tr("A global.cfg from anywhere on the disk", "global.cfg из любого места на диске")).clicked() {
                                actions.push(Action::OpenDialog);
                            }
                            if ui.add(egui::Button::new(icons::labelled(Icon::Import, tr("Import assets…", "Импорт ассетов…"))).min_size(w)).clicked() {
                                actions.push(Action::Import);
                            }
                            ui.add_space(14.0);
                            ui.label(RichText::new(tr("How to build", "Как строить")).strong().color(pal().text_strong));
                            ui.add_space(2.0);
                            super::easy::mode_switch(ui, prefs.easy(), actions);
                            let about = if prefs.easy() {
                                tr("As in a city builder: pick a picture, click on the map.", "Как в градостроительной игре: выберите картинку и щёлкните по карте.")
                            } else {
                                tr("Every panel and setting, with the keys of OMSI's editor or of Blender.", "Все панели и настройки, клавиши редактора OMSI или Blender.")
                            };
                            ui.add(egui::Label::new(RichText::new(about).small().color(pal().text_dim)).wrap());
                            ui.add_space(14.0);
                            ui.label(RichText::new(tr("First steps", "Первые шаги")).strong().color(pal().text_strong));
                            ui.add_space(2.0);
                            for (i, text) in [
                                tr("Make a new map or open one", "Создайте карту или откройте готовую"),
                                tr("Draw the streets with Roads", "Нарисуйте улицы инструментом «Дороги»"),
                                tr("Place buildings and trees", "Поставьте дома и деревья"),
                                tr("Add bus stops and a start point", "Добавьте остановки и точку старта"),
                                tr("Drive it in openOMSI with Test drive", "Проедьте её в openOMSI: «Тест-драйв»"),
                            ]
                            .iter()
                            .enumerate()
                            {
                                first_step(ui, i + 1, text);
                            }
                            // (picked here on the first start; View > Theme later)
                            ui.add_space(14.0);
                            ui.label(RichText::new(tr("Theme", "Тема")).strong().color(pal().text_strong));
                            theme_choice(ui, actions);
                        });
                    };
                    if narrow {
                        ui.vertical(parts);
                    } else {
                        ui.horizontal_top(parts);
                    }
                });
            });
            ui.add_space(12.0);
        }));
    });
    about(root.ctx(), st);
}

/// A step of the welcome card's first steps: its number in a circle, then what to do.
fn first_step(ui: &mut egui::Ui, n: usize, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
        ui.painter().circle_stroke(rect.center(), 8.5, Stroke::new(1.0, pal().widget_stroke_hover));
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, n.to_string(), egui::FontId::proportional(10.5), pal().text_dim);
        ui.add(egui::Label::new(RichText::new(text).small().color(pal().text)).wrap());
    });
}

/// The program's logo (its icon), made into a texture once.
fn logo(ctx: &egui::Context) -> egui::TextureHandle {
    let id = Id::new("logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let size = 128;
    let img = egui::ColorImage::from_rgba_unmultiplied([size, size], &crate::icon::rgba(size as u32));
    let t = ctx.load_texture("logo", img, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

pub(super) fn about(ctx: &egui::Context, st: &mut UiState) {
    let mut open = st.about_open;
    egui::Window::new(icons::labelled(Icon::Info, tr("About Tramo", "О программе"))).open(&mut open).collapsible(false).resizable(true).anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| {
        ui.label(RichText::new(format!("Tramo {}", env!("CARGO_PKG_VERSION"))).strong());
        ui.label(tr("A simple map editor for openOMSI.", "Простой редактор карт для openOMSI."));
        ui.label(tr("Made from openMapper, by turbo-devv and its contributors. Free software under the AGPL-3.0.", "Сделано на основе openMapper (turbo-devv и участники). Свободная программа под лицензией AGPL-3.0."));
        ui.hyperlink_to("github.com/turbo-devv/openMapper", "https://github.com/turbo-devv/openMapper");
        ui.label(RichText::new("Icons: Material Symbols (Google, Apache 2.0)").small().color(pal().text_dim));
    });
    st.about_open = open;
}
