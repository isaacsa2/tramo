//! New bus line: a whole line made step by step, for whoever has never made one. The stops
//! clicked in order, the way back, the times, the buses and their signs; nothing is on the map
//! before the last button, and one undo takes it all back.

use super::*;
use crate::theme::pal;
use crate::timetable::new_line::{way_back, NewLine};

const STEPS: usize = 4;

/// The line being made.
pub(super) struct Wizard {
    step: usize,
    /// (an empty sign: the name of the way's last stop)
    line: NewLine,
    two_way: bool,
    /// The way back was changed by hand: it follows the way there no more.
    own_back: bool,
    /// The times set by hand (else guessed from the way's length).
    minutes: [Option<u32>; 2],
    /// A map without a depot gets one.
    depot: bool,
    /// The way found there and back: for these stops, on this network.
    found: [Option<(Vec<i64>, u64, Route)>; 2],
}

enum Press {
    Cancel,
    Make,
}

impl Wizard {
    fn way_ok(&self, i: usize) -> bool {
        self.found[i].as_ref().is_some_and(|f| f.2.ok())
    }

    /// What is still missing in `step`, in words.
    fn missing(&self, step: usize, tt: &Timetable) -> Option<&'static str> {
        let name = self.line.name.trim();
        match step {
            0 if name.is_empty() => Some(tr("Give the line a number or a name")),
            0 if !timetable::valid_file_name(name) || tt.lines.iter().any(|l| l.name.eq_ignore_ascii_case(name)) => Some(tr("That name is taken or can't be a file name")),
            0 if self.line.there.len() < 2 => Some(tr("Click two stops or more")),
            1 if self.two_way && self.line.back.len() < 2 => Some(tr("Click two stops or more")),
            0 | 1 if !self.way_ok(step) && (step == 0 || self.two_way) => Some(tr("The bus can't drive this way yet")),
            _ => None,
        }
    }
}

impl TimetableUi {
    /// Start a new line, or go on with the one begun.
    pub fn new_line(&mut self, ed: &mut Editor) {
        ed.set_tool(Tool::Select);
        ed.bulldozer = false;
        let Some(doc) = ed.doc.as_ref() else { return };
        self.open = false;
        self.way_edit = false;
        if self.wizard.is_some() {
            return;
        }
        let name = (1..).map(|i| i.to_string()).find(|n| !doc.timetable.lines.iter().any(|l| l.name.eq_ignore_ascii_case(n))).unwrap();
        let group = doc.traffic.depots().next().map(|d| d.name.clone()).unwrap_or_default();
        self.wizard = Some(Wizard { step: 0, line: NewLine { name, group, ..Default::default() }, two_way: true, own_back: false, minutes: [None; 2], depot: true, found: [None, None] });
    }

    pub(super) fn wizard_window(&mut self, ctx: &egui::Context, ed: &mut Editor, roots: Option<&Roots>, actions: &mut Vec<Action>) {
        let Some(mut w) = self.wizard.take() else { return };
        self.open = false;
        // (another tool in hand, as to place a stop that is missing: the clicks are its own)
        self.picking = (w.step == 0 || w.step == 1 && w.two_way) && ed.tool == Tool::Select && !ed.bulldozer;
        ed.pick_mode = self.picking;
        let picked = if self.picking { self.picked_stop(ed) } else { None };
        ed.picked = None;
        let Some(doc) = ed.doc.as_ref() else { return };
        self.ensure_net(doc, roots);
        let there = w.line.there.clone();
        if let Some(id) = picked {
            let list = if w.step == 0 { &mut w.line.there } else { &mut w.line.back };
            if list.last() != Some(&id) {
                list.push(id);
                w.own_back |= w.step == 1;
            }
        }
        let can_depot = doc.traffic.depots().next().is_none() && self.files.exists(crate::traffic::DEPOT_BUS);
        let (mut press, mut pick) = (None, false);
        egui::Window::new(icons::labelled(Icon::Bus, tr("New bus line")))
            .id(egui::Id::new("new line window"))
            .default_pos([310.0, 70.0])
            .default_width(400.0)
            .resizable(true)
            .show(ctx, |ui| {
                ui.label(RichText::new(format!("{} {} / {STEPS}", tr("Step"), w.step + 1)).small().color(pal().text_dim));
                match w.step {
                    0 => self.stops_step(ui, &mut w, actions),
                    1 => self.back_step(ui, &mut w, actions),
                    2 => self.times_step(ui, &mut w, &doc.timetable),
                    _ => self.buses_step(ui, &mut w, doc, can_depot),
                }
                if w.step < 2 && !self.picking && (w.step == 0 || w.two_way) {
                    pick = ui.button(icons::labelled(Icon::Select, tr("Pick stops on the map"))).clicked();
                }
                ui.separator();
                let missing = w.missing(w.step, &doc.timetable);
                if let Some(m) = missing {
                    ui.label(RichText::new(m).color(pal().text_dim));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("Cancel")).clicked() {
                        press = Some(Press::Cancel);
                    }
                    if ui.add_enabled(w.step > 0, egui::Button::new(tr("Previous"))).clicked() {
                        w.step -= 1;
                    }
                    let last = w.step + 1 == STEPS;
                    let label: egui::WidgetText = if last { icons::labelled(Icon::Check, tr("Make the line")).into() } else { tr("Next").into() };
                    if ui.add_enabled(missing.is_none(), egui::Button::new(label)).clicked() {
                        if last {
                            press = Some(Press::Make);
                        } else {
                            w.step += 1;
                        }
                    }
                });
            });
        if w.line.there != there && !w.own_back {
            w.line.back = self.back_of(&w.line.there);
        }
        self.find_ways(doc, &mut w);
        if let Some(Press::Make) = press {
            let line = self.whole(&w, &doc.timetable);
            self.make_line(ed, line, can_depot && w.depot);
        }
        if press.is_some() {
            self.shown = None;
            self.picking = false;
            ed.pick_mode = false;
            return;
        }
        if pick {
            ed.set_tool(Tool::Select);
            ed.bulldozer = false;
        }
        self.wizard = Some(w);
    }

    /// The way back over the stops across the road.
    fn back_of(&self, there: &[i64]) -> Vec<i64> {
        let all: Vec<crate::stops::Found> = self.stops.iter().map(|s| crate::stops::Found { id: s.id, name: s.name.clone(), at: s.pos.truncate() }).collect();
        way_back(&all, there)
    }

    /// The ways of the line, found again where its stops or the roads changed; the one the step
    /// is about is drawn in the view.
    fn find_ways(&mut self, doc: &Document, w: &mut Wizard) {
        let Some(net) = &self.net else { return };
        for (stops, found) in [&w.line.there, &w.line.back].into_iter().zip(&mut w.found) {
            if found.as_ref().is_some_and(|f| f.0 == *stops && f.1 == self.net_key) {
                continue;
            }
            let pos: Vec<Option<DVec3>> = stops.iter().map(|id| self.stops.iter().find(|s| s.id == *id).map(|s| s.pos)).collect();
            let r = if pos.len() >= 2 { route::find(net, &pos, doc.global.left_hand_traffic, None) } else { Route::default() };
            *found = Some((stops.clone(), self.net_key, r));
        }
        let view = usize::from(w.step == 1 && w.two_way);
        if let Some((stops, key, r)) = &w.found[view] {
            if self.shown.as_ref().is_none_or(|s| !s.0.is_empty() || s.1 != *stops || s.2 != *key) {
                // (no trip has an empty name)
                self.shown = Some((String::new(), stops.clone(), *key, r.clone()));
            }
        }
    }

    /// The line with what was left to itself filled in: signs and times.
    fn whole(&self, w: &Wizard, tt: &Timetable) -> NewLine {
        let mut l = w.line.clone();
        l.name = l.name.trim().to_string();
        if !w.two_way {
            l.back.clear();
        }
        for i in 0..2 {
            let stops = if i == 0 { &l.there } else { &l.back };
            if l.signs[i].trim().is_empty() {
                l.signs[i] = stops.last().map(|id| self.stop_name(tt, *id)).unwrap_or_default();
            }
            let length = w.found[i].as_ref().map(|f| f.2.length()).unwrap_or(0.0);
            l.minutes[i] = w.minutes[i].unwrap_or(guess_minutes(length, stops.len()) as u32);
        }
        l
    }

    fn stops_step(&self, ui: &mut egui::Ui, w: &mut Wizard, actions: &mut Vec<Action>) {
        heading(ui, tr("The stops"));
        ui.horizontal(|ui| {
            ui.label(tr("Line"));
            ui.add(egui::TextEdit::singleline(&mut w.line.name).desired_width(90.0));
        });
        ui.label(tr("Click the stops on the map, in the order the bus calls at them. Is one missing? Place it, then come back with the button below."));
        self.stop_list(ui, &mut w.line.there, w.found[0].as_ref().map(|f| &f.2), actions);
    }

    fn back_step(&self, ui: &mut egui::Ui, w: &mut Wizard, actions: &mut Vec<Action>) {
        heading(ui, tr("The way back"));
        ui.horizontal_wrapped(|ui| {
            for (two, label) in [(true, tr("There and back")), (false, tr("One way, or round in a ring"))] {
                if ui.selectable_label(w.two_way == two, label).clicked() {
                    w.two_way = two;
                }
            }
        });
        if !w.two_way {
            return;
        }
        ui.label(tr("The bus comes back by the stops across the road. Change them here if it goes another way."));
        if self.stop_list(ui, &mut w.line.back, w.found[1].as_ref().map(|f| &f.2), actions) {
            w.own_back = true;
        }
        if w.own_back && ui.button(icons::labelled(Icon::Swap, tr("The stops across the road again"))).clicked() {
            w.own_back = false;
            w.line.back = self.back_of(&w.line.there);
        }
    }

    /// The stops in order, to be moved and taken out, and what became of the way between them.
    /// True when they were changed.
    fn stop_list(&self, ui: &mut egui::Ui, stops: &mut Vec<i64>, way: Option<&Route>, actions: &mut Vec<Action>) -> bool {
        let name_of = |id: i64| self.stops.iter().find(|s| s.id == id).map(|s| s.name.clone()).unwrap_or_else(|| format!("#{id} ({})", tr("not on the map")));
        let n = stops.len();
        // (from, to): moved there; to past the end: taken out
        let mut change = None;
        egui::ScrollArea::vertical().id_salt("new line stops").max_height(260.0).show(ui, |ui| {
            for (i, &id) in stops.iter().enumerate() {
                ui.horizontal(|ui| {
                    let dot = if i == 0 { pal().ok } else if i + 1 == n { pal().error } else { pal().text };
                    ui.label(RichText::new(format!("{:>2}.", i + 1)).color(dot).monospace());
                    ui.add(egui::Label::new(RichText::new(name_of(id)).color(pal().text_strong)).truncate());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if small_button(ui, Icon::Delete, tr("Take out")) {
                            change = Some((i, n));
                        }
                        if i + 1 < n && small_button(ui, Icon::Lower, tr("Move down")) {
                            change = Some((i, i + 1));
                        }
                        if i > 0 && small_button(ui, Icon::Raise, tr("Move up")) {
                            change = Some((i, i - 1));
                        }
                        if let Some(s) = self.stops.iter().find(|s| s.id == id) {
                            if small_button(ui, Icon::Focus, tr("Show on the map")) {
                                actions.push(Action::LookAt(s.pos.truncate()));
                            }
                        }
                    });
                });
            }
        });
        if n >= 2 {
            match way {
                Some(r) if r.ok() => {
                    ui.label(RichText::new(format!("{} {:.2} {}", tr("Route found:"), r.length() / 1000.0, tr("km along the roads (blue in the view)"))).color(pal().ok));
                }
                Some(r) => {
                    for p in &r.problems {
                        let text = problem_text(p, r.ways == Some(Ways::Rail), |i| stops.get(i).map(|id| name_of(*id)).unwrap_or_default());
                        ui.label(coloured(icons::labelled(Icon::Warning, &text), pal().warn));
                    }
                }
                None => {
                    ui.label(RichText::new(tr("The roads can't be read without the OMSI 2 folder.")).color(pal().warn));
                }
            }
        }
        match change {
            Some((i, to)) if to < n => stops.swap(i, to),
            Some((i, _)) => {
                stops.remove(i);
            }
            None => return false,
        }
        true
    }

    fn times_step(&self, ui: &mut egui::Ui, w: &mut Wizard, tt: &Timetable) {
        heading(ui, tr("The times"));
        let whole = self.whole(w, tt);
        let number = |ui: &mut egui::Ui, label: &str, v: &mut u32, range: std::ops::RangeInclusive<u32>| {
            ui.label(label);
            let r = ui.add(egui::DragValue::new(v).range(range).suffix(tr(" min")));
            ui.end_row();
            r.changed()
        };
        egui::Grid::new("new line times").num_columns(2).show(ui, |ui| {
            for (label, v) in [(tr("First bus leaves at"), &mut w.line.first), (tr("Last bus leaves at"), &mut w.line.last)] {
                ui.label(label);
                let mut t = (*v / 60, *v % 60);
                ui.horizontal(|ui| time_edit(ui, &mut t));
                *v = t.0 * 60 + t.1;
                ui.end_row();
            }
            number(ui, tr("One bus every"), &mut w.line.every, 1..=600);
            number(ui, tr("Break at each end"), &mut w.line.pause, 0..=120);
            for (i, label) in [tr("Time there"), tr("Time back")].into_iter().enumerate().take(if w.two_way { 2 } else { 1 }) {
                let mut m = whole.minutes[i];
                if number(ui, label, &mut m, 1..=600) {
                    w.minutes[i] = Some(m);
                }
            }
            ui.label(tr("Runs on"));
            let days = [(ALL_DAYS, tr("Every day")), (0x1f | 0x300, tr("Monday to Friday")), (0x60 | 0x80 | 0x300, tr("Weekends and holidays"))];
            let now = days.iter().find(|d| d.0 == w.line.days).map(|d| d.1).unwrap_or_default();
            egui::ComboBox::from_id_salt("new line days").selected_text(now).width(190.0).show_ui(ui, |ui| {
                for (mask, label) in days {
                    ui.selectable_value(&mut w.line.days, mask, label);
                }
            });
            ui.end_row();
        });
        let buses = self.whole(w, tt).buses();
        let departures: usize = buses.iter().map(|b| b.iter().filter(|d| d.0 == 0).count()).sum();
        ui.label(RichText::new(format!("{} {}   {} {departures}", tr("Buses needed:"), buses.len(), tr("Departures from the first stop:"))).color(pal().ok));
    }

    fn buses_step(&self, ui: &mut egui::Ui, w: &mut Wizard, doc: &Document, can_depot: bool) {
        heading(ui, tr("The buses and their signs"));
        egui::Grid::new("new line buses").num_columns(2).show(ui, |ui| {
            // (an empty sign shows what it will say)
            let hint = self.whole(w, &doc.timetable).signs;
            for (i, label) in [tr("Sign there"), tr("Sign back")].into_iter().enumerate().take(if w.two_way { 2 } else { 1 }) {
                ui.label(label);
                ui.add(egui::TextEdit::singleline(&mut w.line.signs[i]).hint_text(hint[i].clone()).desired_width(200.0));
                ui.end_row();
            }
            if doc.traffic.depots().next().is_some() {
                ui.label(tr("Buses from"));
                let nobody = tr("No AI buses: only you drive it");
                let now = if w.line.group.is_empty() { nobody.to_string() } else { w.line.group.clone() };
                egui::ComboBox::from_id_salt("new line depot").selected_text(now).width(200.0).show_ui(ui, |ui| {
                    for d in doc.traffic.depots() {
                        ui.selectable_value(&mut w.line.group, d.name.clone(), d.name.as_str());
                    }
                    ui.selectable_value(&mut w.line.group, String::new(), nobody);
                });
                ui.end_row();
            }
        });
        if can_depot && check(ui, w.depot, tr("Add a depot with OMSI 2's MAN buses")) {
            w.depot = !w.depot;
        }
        ui.label(RichText::new(tr("The line comes beside those the map has: none of them is changed. Everything can be changed later under Lines and timetable.")).small().color(pal().text_dim));
    }

    /// The line put on the map in one undo step.
    fn make_line(&mut self, ed: &mut Editor, line: NewLine, depot: bool) {
        let Some(doc) = ed.doc.as_mut() else { return };
        let (before, traffic) = (doc.timetable.clone(), doc.traffic.clone());
        self.sync_stops(doc);
        let serve = |id: i64| self.stops.iter().find(|s| s.id == id).map(|s| s.kind.serve()).unwrap_or(0);
        let Some((name, trips)) = line.add_to(&mut doc.timetable, serve) else { return };
        if depot {
            // (only this line's buses: another's tours without any stay so)
            let group = new_depot(doc);
            for t in doc.timetable.lines.iter_mut().filter(|l| l.name == name).flat_map(|l| &mut l.tours) {
                t.ai_group = group.clone();
            }
        }
        // (the map's own depot files learn the new destinations)
        crate::ui_hof::follow_lines(doc);
        self.beside.extend(trips.iter().map(|t| lower(t)));
        self.reroute(doc);
        self.select_line(&doc.timetable, Some(name.clone()));
        let traffic = (traffic != doc.traffic).then_some(traffic);
        ed.history.push_snapshot(tr("New bus line"), crate::history::Snapshot { timetable: Some(before), traffic, ..Default::default() });
        ed.toast(format!("{} {name}", tr("Line made:")));
    }
}
