//! What openOMSI adds to a map (Map menu): the places of a depot's buses, the map's radio
//! stations, its climate, where its live weather comes from, and the people and events of careers
//! on it. OMSI 2 passes over all of it.

use egui::{Color32, RichText};
use glam::{DVec2, DVec3};
use omsi_map::global::Bay;

use crate::doc::Document;
use crate::editor::Editor;
use crate::extras::{self, Answer, Area, Climate, Event, Kept};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::pal;
use crate::ui::{check, prop_row};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Depot,
    Radio,
    Climate,
    Weather,
    Career,
}

pub struct ExtrasWindow {
    pub open: bool,
    /// It was open in the last frame.
    shown: bool,
    page: Page,
    kept: Kept,
    /// A row of places to add: how many, how far apart, how long a bus.
    row: (i32, f64, f64),
}

impl Default for ExtrasWindow {
    fn default() -> Self {
        ExtrasWindow { open: false, shown: false, page: Page::Depot, kept: Kept::default(), row: (5, 4.0, 13.5) }
    }
}

const BAY_WIDTH: f64 = 3.2;

fn note(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(pal().text_dim));
}

fn line(ui: &mut egui::Ui, value: &mut String, hint: &str, width: f32) -> bool {
    ui.add(egui::TextEdit::singleline(value).hint_text(hint).desired_width(width)).changed()
}

/// A long text up to the button that takes its row out; whether that was pressed. (The button is
/// laid first: a width reckoned beforehand made the window grow with every frame.)
fn line_and_delete(ui: &mut egui::Ui, value: &mut String, hint: &str) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let gone = icons::small(ui, Icon::Delete, tr("Delete", "Удалить")).clicked();
        let width = ui.available_width();
        line(ui, value, hint, width);
        gone
    })
    .inner
}

/// `n` places side by side from `at`, for buses facing `heading`.
fn row_of(at: DVec3, heading: f64, n: i32, apart: f64, length: f64) -> Vec<Bay> {
    let h = heading.to_radians();
    let right = DVec2::new(h.cos(), -h.sin());
    (0..n)
        .map(|i| {
            let p = at.truncate() + right * (f64::from(i) * apart);
            Bay { pos: [p.x, p.y, at.z], heading, length, workshop: false }
        })
        .collect()
}

impl ExtrasWindow {
    /// The files are read again for another map.
    fn follow(&mut self, doc: &Document) {
        // (opened again: another program may have written them meanwhile)
        if self.kept.dir != doc.dir || !self.shown && !self.kept.changed() {
            self.kept = Kept::load(&doc.dir, doc.source.as_deref().unwrap_or(&doc.dir));
        }
    }

    /// The map was saved: its files go with it.
    pub fn saved(&mut self, ed: &mut Editor) {
        let Some(doc) = ed.doc.as_ref().filter(|d| d.dir == self.kept.dir) else { return };
        if let Err(e) = self.kept.save(&extras::starts(doc)) {
            ed.error(format!("{}: {e}", tr("The files for openOMSI could not be written", "Не удалось записать файлы для openOMSI")));
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, at: DVec3, facing: f64, guest: bool) {
        let Some(doc) = ed.doc.as_ref() else { return };
        if !self.open {
            self.shown = false;
            return;
        }
        self.follow(doc);
        self.shown = true;
        let mut open = true;
        let before = self.kept.changed();
        egui::Window::new(icons::labelled(Icon::Bus, tr("For openOMSI…", "Для openOMSI…").trim_end_matches('…'))).id(egui::Id::new("map extras")).open(&mut open).default_pos([330.0, 90.0]).default_size([500.0, 520.0]).resizable(true).show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (p, name) in [(Page::Depot, tr("Depot", "Депо")), (Page::Radio, tr("Radio", "Радио")), (Page::Climate, tr("Climate", "Климат")), (Page::Weather, tr("Live weather", "Живая погода")), (Page::Career, tr("Career", "Карьера"))] {
                    ui.selectable_value(&mut self.page, p, name);
                }
            });
            ui.separator();
            // (these files are not part of a session: the host has them)
            if guest && self.page != Page::Depot {
                note(ui, tr("In multiplayer the host saves the map. Leave the session to save this as a copy of your own.", "В совместной правке карту сохраняет хост. Выйдите из сессии, чтобы сохранить копию для себя."));
                ui.disable();
            }
            for f in &self.kept.unread {
                ui.label(RichText::new(format!("{f}: {}", tr("could not be read; it is replaced only if you change this page", "не удалось прочитать; файл заменится, только если изменить эту страницу"))).color(pal().warn));
            }
            egui::ScrollArea::vertical().auto_shrink([false, true]).show(ui, |ui| match self.page {
                Page::Depot => self.depot(ui, ed, at, facing),
                Page::Radio => self.radio(ui),
                Page::Climate => self.climate(ui),
                Page::Weather => self.weather(ui, ed),
                Page::Career => self.career(ui),
            });
        });
        self.open = open;
        // (they are written with the map: so it has something to save)
        if self.kept.changed() && !before {
            if let Some(d) = ed.doc.as_mut() {
                d.global_dirty = true;
            }
        }
    }

    fn depot(&mut self, ui: &mut egui::Ui, ed: &mut Editor, at: DVec3, facing: f64) {
        let Some(doc) = ed.doc.as_mut() else { return };
        note(ui, tr("With parking places the map is a depot: in openOMSI the buses of the player's own depot stand on them.", "Со стоянками карта становится депо: в openOMSI на них стоят автобусы из депо игрока."));
        ui.add_space(4.0);
        let before = doc.global.clone();
        let mut add = false;
        let bays = &mut doc.global.bays;
        ui.horizontal_wrapped(|ui| {
            ui.add(egui::DragValue::new(&mut self.row.0).range(1..=50).prefix("× "));
            ui.label(tr("apart", "шаг"));
            ui.add(egui::DragValue::new(&mut self.row.1).range(3.0..=30.0).speed(0.1).suffix(" m"));
            ui.label(tr("bus up to", "автобус до"));
            ui.add(egui::DragValue::new(&mut self.row.2).range(5.0..=40.0).speed(0.1).suffix(" m"));
            if ui.button(icons::labelled(Icon::Add, tr("Add in the middle of the view", "Добавить в центре вида"))).clicked() {
                add = true;
            }
        });
        ui.add_space(6.0);
        let mut remove = None;
        for (i, b) in bays.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", i + 1)).color(pal().text_dim));
                ui.add(egui::DragValue::new(&mut b.pos[0]).speed(0.1).max_decimals(2).prefix("X "));
                ui.add(egui::DragValue::new(&mut b.pos[1]).speed(0.1).max_decimals(2).prefix("Y "));
                ui.add(egui::DragValue::new(&mut b.heading).speed(1.0).max_decimals(1).suffix("°"));
                ui.add(egui::DragValue::new(&mut b.length).range(5.0..=40.0).clamp_existing_to_range(false).speed(0.1).suffix(" m"));
                check(ui, &mut b.workshop, tr("workshop", "мастерская"));
                if icons::small(ui, Icon::Delete, tr("Delete", "Удалить")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            bays.remove(i);
        }
        if add {
            let mut row = row_of(at, facing.round(), self.row.0, self.row.1, self.row.2);
            for b in &mut row {
                b.pos[2] = (doc.ground(DVec2::new(b.pos[0], b.pos[1])) * 100.0).round() / 100.0;
            }
            doc.global.bays.extend(row);
            doc.global.bays.truncate(500);
        }
        if doc.global.bays != before.bays {
            let order = doc.order.clone();
            doc.global_dirty = true;
            ed.history.push_snapshot(tr("Depot", "Депо"), crate::history::Snapshot { global: Some((before, order)), timetable: None, traffic: None, descriptions: None, groups: None });
        }
    }

    fn radio(&mut self, ui: &mut egui::Ui) {
        note(ui, tr("The stations come first on the bus radio while this map is driven. After the address, frequencies: | 94.6 for everywhere, | 94.6 @ 1200, -300 near a place of the map.", "Эти станции идут первыми в радио автобуса на этой карте. После адреса — частоты: | 94.6 везде, | 94.6 @ 1200, -300 рядом с местом на карте."));
        ui.add_space(4.0);
        let list = &mut self.kept.now.radio;
        let mut remove = None;
        for (i, (name, address)) in list.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                line(ui, name, tr("Name", "Название"), 120.0);
                if line_and_delete(ui, address, "https://…/stream.mp3 | 94.6") {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            list.remove(i);
        }
        if ui.button(icons::labelled(Icon::Add, tr("Add", "Добавить"))).clicked() {
            list.push((String::new(), String::new()));
        }
    }

    fn climate(&mut self, ui: &mut egui::Ui) {
        note(ui, tr("The natural weather of openOMSI follows these monthly means.", "Естественная погода openOMSI следует этим средним по месяцам."));
        ui.add_space(4.0);
        let c = &mut self.kept.now.climate;
        let mut own = c.is_some();
        if check(ui, &mut own, tr("The map has a climate of its own", "У карты свой климат")).changed() {
            *c = own.then(Climate::default);
        }
        if let Some(c) = c {
            egui::Grid::new("climate").num_columns(3).striped(true).show(ui, |ui| {
                for m in 0..12 {
                    ui.label(crate::ui_mapsettings::month_name(m));
                    ui.add(egui::DragValue::new(&mut c.temp[m]).range(-100.0..=100.0).clamp_existing_to_range(false).speed(0.1).max_decimals(1).suffix(" °C"));
                    ui.add(egui::DragValue::new(&mut c.rain[m]).range(0.0..=5000.0).clamp_existing_to_range(false).speed(1.0).max_decimals(0).suffix(" mm"));
                    ui.end_row();
                }
            });
        }
    }

    fn weather(&mut self, ui: &mut egui::Ui, ed: &Editor) {
        note(ui, tr("The real weather of the area whose start point is nearest (Tomorrow.io; every player needs a key of their own). No key belongs in here.", "Настоящая погода района, чья точка старта ближе всего (Tomorrow.io; каждому игроку нужен свой ключ). Ключ сюда не записывают."));
        ui.add_space(4.0);
        let Some(doc) = ed.doc.as_ref() else { return };
        let starts = extras::starts(doc);
        let w = &mut self.kept.now.weather;
        let mut remove = None;
        for (i, g) in w.groups.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                line(ui, &mut g.name, tr("Name", "Название"), 150.0);
                ui.add(egui::DragValue::new(&mut g.latitude).range(-90.0..=90.0).clamp_existing_to_range(false).speed(0.01).max_decimals(6).prefix("φ "));
                ui.add(egui::DragValue::new(&mut g.longitude).range(-180.0..=180.0).clamp_existing_to_range(false).speed(0.01).max_decimals(6).prefix("λ "));
                if icons::small(ui, Icon::Delete, tr("Delete", "Удалить")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            w.groups.remove(i);
        }
        if ui.button(icons::labelled(Icon::Add, tr("Add", "Добавить"))).clicked() {
            w.groups.push(Area { name: String::new(), latitude: 0.0, longitude: 0.0, spawnpoints: Vec::new() });
        }
        if w.groups.is_empty() {
            return;
        }
        ui.add_space(6.0);
        if starts.is_empty() {
            ui.label(RichText::new(tr("No start point", "Нет точки старта")).color(pal().warn));
        }
        egui::Grid::new("weather starts").num_columns(2).striped(true).show(ui, |ui| {
            for s in &starts {
                ui.label(&s.name);
                let of = w.groups.iter().position(|g| g.spawnpoints.iter().any(|p| p.object_id == s.object_id && p.tile == s.tile));
                let mut to = of;
                let shown = |i: usize, g: &Area| if g.name.is_empty() { format!("{}", i + 1) } else { g.name.clone() };
                egui::ComboBox::from_id_salt(("weather of", s.object_id)).selected_text(of.map(|i| shown(i, &w.groups[i])).unwrap_or_else(|| "–".into())).show_ui(ui, |ui| {
                    ui.selectable_value(&mut to, None, "–");
                    for (i, g) in w.groups.iter().enumerate() {
                        ui.selectable_value(&mut to, Some(i), shown(i, g));
                    }
                });
                if to != of {
                    for g in &mut w.groups {
                        g.spawnpoints.retain(|p| p.object_id != s.object_id || p.tile != s.tile);
                    }
                    if let Some(i) = to {
                        w.groups[i].spawnpoints.push(s.clone());
                    }
                }
                ui.end_row();
            }
        });
        if w.groups.iter().any(|g| g.spawnpoints.is_empty()) {
            note(ui, tr("An area without a start point is not saved.", "Район без точки старта не сохраняется."));
        }
    }

    fn career(&mut self, ui: &mut egui::Ui) {
        note(ui, tr("People and events for careers on this map, in the map's own language. What is left empty the game makes up.", "Люди и события для карьеры на этой карте, на языке карты. Пустое игра придумает сама."));
        ui.add_space(4.0);
        let c = &mut self.kept.now.career;
        egui::Grid::new("career people").num_columns(2).show(ui, |ui| {
            for (name, v) in [(tr("Tutor", "Наставник"), &mut c.people.tutor), (tr("Dispatcher", "Диспетчер"), &mut c.people.dispatcher), (tr("Trainee", "Стажёр"), &mut c.people.trainee), (tr("Rival", "Соперник"), &mut c.people.rival)] {
                prop_row(ui, name, |ui| {
                    line(ui, v, "", 240.0);
                });
            }
        });
        ui.label(tr("Regular passengers, one per line", "Постоянные пассажиры, по одному в строке"));
        let mut regulars = c.regulars.join("\n");
        if ui.add(egui::TextEdit::multiline(&mut regulars).desired_rows(2).desired_width(f32::INFINITY)).changed() {
            c.regulars = regulars.split('\n').map(str::to_string).take(60).collect();
            if regulars.is_empty() {
                c.regulars.clear();
            }
        }
        ui.add_space(6.0);
        let mut remove = None;
        for (i, e) in c.events.iter_mut().enumerate() {
            let title = if e.who.is_empty() { format!("{} {}", tr("Event", "Событие"), i + 1) } else { e.who.clone() };
            egui::CollapsingHeader::new(title).id_salt(("career event", i)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    line(ui, &mut e.who, tr("Who", "Кто"), 180.0);
                    line(ui, &mut e.line, tr("Line (empty: any)", "Маршрут (пусто: любой)"), 150.0);
                    if icons::small(ui, Icon::Delete, tr("Delete", "Удалить")).clicked() {
                        remove = Some(i);
                    }
                });
                ui.add(egui::TextEdit::multiline(&mut e.text).hint_text(tr("What they say", "Что говорит")).desired_rows(2).char_limit(400).desired_width(f32::INFINITY));
                let mut gone = None;
                for (j, a) in e.answers.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        line(ui, &mut a.text, tr("Answer", "Ответ"), 130.0);
                        if line_and_delete(ui, &mut a.reply, tr("What happens then", "Что происходит")) {
                            gone = Some(j);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut a.money).range(-300..=300).clamp_existing_to_range(false).prefix(format!("{} ", tr("Money", "Деньги"))));
                        ui.add(egui::DragValue::new(&mut a.reputation).range(-10..=10).clamp_existing_to_range(false).speed(0.1).prefix(format!("{} ", tr("Reputation", "Репутация"))));
                        ui.add(egui::DragValue::new(&mut a.trust).range(-10..=10).clamp_existing_to_range(false).speed(0.1).prefix(format!("{} ", tr("Trust", "Доверие"))));
                    });
                }
                if let Some(j) = gone {
                    e.answers.remove(j);
                }
                if e.answers.len() < 3 && ui.button(icons::labelled(Icon::Add, tr("Answer", "Ответ"))).clicked() {
                    e.answers.push(Answer::default());
                }
            });
        }
        if let Some(i) = remove {
            c.events.remove(i);
        }
        if c.events.len() < 60 && ui.button(icons::labelled(Icon::Add, tr("Event", "Событие"))).clicked() {
            c.events.push(Event { answers: vec![Answer::default()], ..Default::default() });
        }
        if c.events.iter().any(|e| e.text.trim().is_empty() || e.answers.iter().all(|a| a.text.trim().is_empty())) {
            note(ui, tr("The game passes over an event without words or without an answer.", "Событие без слов или без ответа игра пропускает."));
        }
    }

    /// The depot's places on the map, while their page is open.
    pub fn paint(&self, ctx: &egui::Context, ed: &Editor, cam: &crate::camera::Camera, view: egui::Rect) {
        let (true, Page::Depot, Some(doc)) = (self.open, self.page, ed.doc.as_ref()) else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("depot places"))).with_clip_rect(view);
        for (i, b) in doc.global.bays.iter().enumerate() {
            let (sin, cos) = b.heading.to_radians().sin_cos();
            let (ahead, right) = (DVec2::new(sin, cos), DVec2::new(cos, -sin));
            let at = |along: f64, across: f64| {
                let p = DVec2::new(b.pos[0], b.pos[1]) + ahead * along + right * across;
                crate::selection::project(cam, DVec3::new(p.x, p.y, doc.ground(p) + 0.2), view.width(), view.height()).map(|(x, y)| view.min + egui::vec2(x, y))
            };
            let (l, w) = (b.length / 2.0, BAY_WIDTH / 2.0);
            // (the front end pointed, so one sees which way the bus faces)
            let shape: Option<Vec<egui::Pos2>> = [(-l, -w), (l - 1.5, -w), (l, 0.0), (l - 1.5, w), (-l, w)].iter().map(|(a, c)| at(*a, *c)).collect();
            let color = if b.workshop { Color32::from_rgb(230, 150, 50) } else { Color32::from_rgb(70, 170, 240) };
            if let Some(s) = shape {
                painter.add(egui::Shape::convex_polygon(s, color.gamma_multiply(0.25), egui::Stroke::new(2.0, color)));
            }
            if let Some(p) = at(0.0, 0.0) {
                painter.text(p, egui::Align2::CENTER_CENTER, i + 1, egui::FontId::proportional(12.0), Color32::WHITE);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Buses side by side, not one in front of the other; the map's file gives the places and the
    /// traffic laws back.
    #[test]
    fn a_row_of_places_is_written_and_read() {
        let row = row_of(DVec3::new(100.0, 50.0, 0.1), 90.0, 3, 4.0, 13.5);
        // (facing east, the next one is to the south)
        assert!((row[2].pos[0] - 100.0).abs() < 1e-9 && (row[2].pos[1] - 42.0).abs() < 1e-9);
        let mut doc = crate::selection::tests::flat_map(1);
        doc.global.bays = row.clone();
        doc.global.bays[1].workshop = true;
        doc.global.traffic_rules = Some("de".into());
        let text = crate::doc::save::global_text(&doc);
        let back = omsi_map::GlobalCfg::parse(&omsi_cfg::CfgFile::from_str("global.cfg", &text));
        assert_eq!(back.bays.len(), 3);
        assert!(back.bays[1].workshop && !back.bays[0].workshop && back.bays[0].length == 13.5 && back.bays[0].heading == 90.0);
        assert_eq!(back.traffic_rules.as_deref(), Some("de"));
        // and they are not kept a second time as something unknown
        let lines: Vec<String> = text.lines().map(str::to_string).collect();
        assert!(crate::doc::save::foreign_blocks(&lines).is_empty());
    }
}
