//! A road put together from its parts: lanes, a bus lane, cycle lanes, parking, footways and a
//! strip in the middle, dragged onto a picture of the road from the side. Made, it is a road type
//! like any other (`road_maker`), with its lines painted and its bus lanes for buses only.

use std::collections::BTreeMap;

use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use tramo_roadnet::section::{Line, Markings, Median, Section, Side, Surface};

use crate::editor::{DesignLooks, Editor};
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::install::Roots;
use crate::road_rules::{LaneRules, TypeRules, Vehicles};
use crate::theme::pal;
use crate::ui::{check, Action};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Car,
    Bus,
    Bike,
    Parking,
    Grass,
    Walk,
    Middle,
}

impl Part {
    const ALL: [Part; 7] = [Part::Car, Part::Bus, Part::Bike, Part::Parking, Part::Grass, Part::Walk, Part::Middle];

    fn label(self) -> &'static str {
        match self {
            Part::Car => trc("a part of a road", "Lane"),
            Part::Bus => trc("a part of a road", "Bus lane"),
            Part::Bike => trc("a part of a road", "Cycle lane"),
            Part::Parking => trc("a part of a road", "Parking"),
            Part::Grass => trc("a part of a road", "Grass strip"),
            Part::Walk => trc("a part of a road", "Footway"),
            Part::Middle => trc("a part of a road", "Middle strip"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Part::Car => Icon::Car,
            Part::Bus => Icon::Bus,
            Part::Bike => Icon::Route,
            Part::Parking => Icon::Parking,
            Part::Grass => Icon::Tree,
            Part::Walk => Icon::Walk,
            Part::Middle => Icon::Flatten,
        }
    }

    fn colour(self) -> Color32 {
        match self {
            Part::Car => Color32::from_rgb(84, 86, 90),
            Part::Bus => Color32::from_rgb(126, 72, 60),
            Part::Bike => Color32::from_rgb(160, 84, 70),
            Part::Parking => Color32::from_rgb(104, 106, 112),
            Part::Grass | Part::Middle => Color32::from_rgb(86, 128, 70),
            Part::Walk => Color32::from_rgb(168, 164, 154),
        }
    }
}

/// What lies on one side of the road's middle, from there outwards.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Half {
    cars: u8,
    bus: bool,
    bike: bool,
    parking: bool,
    grass: bool,
    walk: bool,
}

impl Half {
    fn lanes(&self) -> u8 {
        self.cars + self.bus as u8
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Road {
    /// Left and right of the middle, as the road is drawn. Traffic comes towards one on the left
    /// (on a map where it keeps left, on the right).
    halves: [Half; 2],
    middle: bool,
    lane: f64,
    bike: f64,
    parking: f64,
    grass: f64,
    walk: f64,
    strip: f64,
    yellow: bool,
}

impl Default for Road {
    fn default() -> Self {
        let half = Half { cars: 1, bus: false, bike: false, parking: false, grass: false, walk: true };
        Road { halves: [half; 2], middle: false, lane: 3.25, bike: 1.5, parking: 2.2, grass: 1.5, walk: 2.5, strip: 2.0, yellow: true }
    }
}

impl Road {
    /// The most lanes for cars on a side.
    const MOST: u8 = 4;

    /// `p` put on a side, in its place there. Whether anything changed.
    fn add(&mut self, p: Part, side: usize) -> bool {
        let before = self.clone();
        let h = &mut self.halves[side];
        match p {
            Part::Car => h.cars = (h.cars + 1).min(Self::MOST),
            Part::Bus => h.bus = true,
            Part::Bike => h.bike = true,
            Part::Parking => h.parking = true,
            // (it lies between the kerb and the footway)
            Part::Grass => (h.grass, h.walk) = (true, true),
            Part::Walk => h.walk = true,
            Part::Middle => self.middle = true,
        }
        *self != before
    }

    /// `p` taken off a side. The road's last lane stays.
    fn remove(&mut self, p: Part, side: usize) -> bool {
        let before = self.clone();
        let h = &mut self.halves[side];
        match p {
            Part::Car => h.cars = h.cars.saturating_sub(1),
            Part::Bus => h.bus = false,
            Part::Bike => h.bike = false,
            Part::Parking => h.parking = false,
            Part::Grass => h.grass = false,
            Part::Walk => (h.grass, h.walk) = (false, false),
            Part::Middle => self.middle = false,
        }
        if self.halves.iter().map(Half::lanes).sum::<u8>() == 0 {
            *self = before;
            return false;
        }
        *self != before
    }

    fn width(&self, p: Part) -> f64 {
        match p {
            Part::Car | Part::Bus => self.lane,
            Part::Bike => self.bike,
            Part::Parking => self.parking,
            Part::Grass => self.grass,
            Part::Walk => self.walk,
            Part::Middle => self.strip,
        }
    }

    fn two_way(&self) -> bool {
        self.halves.iter().all(|h| h.lanes() > 0)
    }

    /// The parts from left to right, with their side.
    fn across(&self) -> Vec<(Part, usize)> {
        let outwards = |side: usize| {
            let h = self.halves[side];
            let has = [(Part::Bus, h.bus), (Part::Bike, h.bike), (Part::Parking, h.parking), (Part::Grass, h.grass), (Part::Walk, h.walk)];
            (0..h.cars).map(|_| Part::Car).chain(has.into_iter().filter(|p| p.1).map(|p| p.0)).map(|p| (p, side)).collect::<Vec<_>>()
        };
        let mut v = outwards(0);
        v.reverse();
        // (between the two ways: a one-way road has no strip there)
        if self.middle && self.two_way() {
            v.push((Part::Middle, 1));
        }
        v.extend(outwards(1));
        v
    }

    fn section(&self, left_hand: bool) -> Section {
        let side = |h: &Half| {
            let (bike, parking) = (if h.bike { self.bike } else { 0.0 }, if h.parking { self.parking } else { 0.0 });
            Side { shoulder: bike + parking, bike, parking, kerb: 0.15, verge: if h.grass { self.grass } else { 0.0 }, verge_surface: Surface::Grass, sidewalk: if h.walk { self.walk } else { 0.0 }, sidewalk_surface: Surface::PavingStones, ..Default::default() }
        };
        let [l, r] = &self.halves;
        // the bus lanes, beside the kerb: a bit by the lane's place from the left, as its drivers
        // see it
        let bit = |h: &Half, from_left: bool| if h.bus { 1u16 << if from_left { 0 } else { h.lanes() - 1 } } else { 0 };
        let bus = match (self.two_way(), left_hand) {
            (true, false) => [bit(r, false), bit(l, false)],
            (true, true) => [bit(l, true), bit(r, true)],
            // (one way: seen as the road is drawn)
            (false, _) => [bit(r, false) | bit(l, true), 0],
        };
        let middle = self.middle && self.two_way();
        Section {
            lanes_fwd: r.lanes(),
            lanes_back: l.lanes(),
            lane_width: self.lane,
            median: if middle { Median::Grass } else { Median::None },
            median_width: if middle { self.strip } else { 0.0 },
            sides: [side(l), side(r)],
            bus,
            surface: Surface::Asphalt,
            markings: Markings { centre: if l.lanes() + r.lanes() > 2 { Line::Double } else { Line::Dashed }, lanes: Line::Dashed, edges: Line::Solid, yellow_centre: self.yellow },
            style: String::new(),
        }
    }

    /// Its bus lanes by their `[path]` numbers, as `RoadSpec::sli` writes them: the left footway,
    /// the left side's lanes from the kerb in, the right side's from the middle out.
    fn bus_paths(&self) -> Vec<i32> {
        let [l, r] = &self.halves;
        let first = l.walk as i32;
        let mut v = Vec::new();
        if l.bus {
            v.push(first);
        }
        if r.bus {
            v.push(first + (l.lanes() + r.lanes()) as i32 - 1);
        }
        v
    }
}

/// What is being dragged: a part, and the side it is taken from (none: a new one).
#[derive(Debug, Clone, Copy)]
struct Held {
    part: Part,
    from: Option<usize>,
}

#[derive(Default)]
pub struct RoadParts {
    pub open: bool,
    road: Road,
    name: String,
    error: Option<String>,
}

impl RoadParts {
    pub fn window(&mut self, ctx: &egui::Context, ed: &mut Editor, roots: Option<&Roots>, actions: &mut Vec<Action>) {
        if !self.open {
            return;
        }
        let Some(roots) = roots else { return };
        let mut open = self.open;
        egui::Window::new(icons::labelled(Icon::Construction, tr("Build a road from its parts"))).open(&mut open).default_width(640.0).show(ctx, |ui| {
            ui.label(RichText::new(tr("Drag a part onto the side of the road it goes on, or click it for both sides. Drag one off the road, or click it there, to take it away.")).small().color(pal().text_dim));
            ui.horizontal_wrapped(|ui| {
                for p in Part::ALL {
                    let r = ui.add(egui::Button::new(icons::labelled(p.icon(), p.label())).sense(Sense::click_and_drag()));
                    r.dnd_set_drag_payload(Held { part: p, from: None });
                    if r.clicked() {
                        self.road.add(p, 0);
                        if p != Part::Middle {
                            self.road.add(p, 1);
                        }
                    }
                }
            });
            self.picture(ui);
            self.numbers(ui);
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(220.0).hint_text(tr("given by itself")));
                let r = ui.button(icons::labelled(Icon::Road, tr("Make it and build with it")));
                if r.on_hover_text(tr("A road type of its own in Splines\\Tramo of the content folder, chosen in the Roads tool")).clicked() {
                    match self.make(ed, roots) {
                        Ok(rel) => {
                            self.error = None;
                            actions.push(Action::RoadMade(rel));
                        }
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
            });
            if let Some(e) = &self.error {
                ui.colored_label(pal().error, e);
            }
        });
        self.open = open;
        // the part in hand, at the pointer
        if let (Some(h), Some(at)) = (egui::DragAndDrop::payload::<Held>(ctx), ctx.pointer_interact_pos()) {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("road part")));
            let r = Rect::from_center_size(at, Vec2::new(28.0, 28.0));
            painter.rect(r, CornerRadius::same(5), h.part.colour(), Stroke::new(1.5, Color32::WHITE), egui::StrokeKind::Inside);
            icons::paint(&painter, h.part.icon(), at, 18.0, Color32::WHITE);
        }
    }

    /// The road from the side, each part as wide as it is.
    fn picture(&mut self, ui: &mut egui::Ui) {
        let (canvas, painter) = ui.allocate_painter(Vec2::new(ui.available_width().max(320.0), 130.0), Sense::hover());
        let rect = canvas.rect;
        painter.rect_filled(rect, CornerRadius::same(6), pal().view);
        let parts = self.road.across();
        let total: f64 = parts.iter().map(|p| self.road.width(p.0)).sum();
        let scale = ((rect.width() - 24.0) as f64 / total.max(1.0)).min(26.0);
        let mut x = rect.center().x - (total * scale / 2.0) as f32;
        let ground = rect.bottom() - 34.0;
        // where the middle of the road is on the picture: a part dropped left of it goes left
        let left: f64 = parts.iter().filter(|p| p.1 == 0).map(|p| self.road.width(p.0)).sum();
        let strip = if parts.iter().any(|p| p.0 == Part::Middle) { self.road.strip } else { 0.0 };
        let middle = x + ((left + strip / 2.0) * scale) as f32;
        let mut take: Option<(Part, usize)> = None;
        for (i, (p, side)) in parts.iter().enumerate() {
            let w = (self.road.width(*p) * scale) as f32;
            let raised = matches!(p, Part::Walk | Part::Grass | Part::Middle);
            let r = Rect::from_min_max(Pos2::new(x, ground - if raised { 30.0 } else { 24.0 }), Pos2::new(x + w - 1.0, ground));
            let resp = ui.interact(r, egui::Id::new(("road part", i)), Sense::click_and_drag());
            resp.dnd_set_drag_payload(Held { part: *p, from: Some(*side) });
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, p.label()));
            painter.rect(r, CornerRadius::ZERO, if resp.hovered() { p.colour().gamma_multiply(1.35) } else { p.colour() }, Stroke::NONE, egui::StrokeKind::Inside);
            if w > 15.0 {
                icons::paint(&painter, p.icon(), r.center(), 14.0, Color32::WHITE);
            }
            if resp.on_hover_text(format!("{} · {:.2} m\n{}", p.label(), self.road.width(*p), tr("Click to take it away, drag it to the other side"))).clicked() {
                take = Some((*p, *side));
            }
            x += w;
        }
        painter.line_segment([Pos2::new(middle, rect.top() + 10.0), Pos2::new(middle, ground + 6.0)], Stroke::new(1.0, pal().text_dim));
        painter.text(Pos2::new(rect.center().x, rect.bottom() - 14.0), egui::Align2::CENTER_CENTER, format!("{total:.1} m"), egui::FontId::proportional(12.0), pal().text_dim);
        if let Some((p, side)) = take {
            self.take(p, side);
        }
        // a part let go of: on a side of the road, or off it
        let Some(at) = ui.ctx().pointer_interact_pos() else { return };
        if canvas.dnd_hover_payload::<Held>().is_some() {
            painter.rect_stroke(rect, CornerRadius::same(6), Stroke::new(2.0, pal().accent), egui::StrokeKind::Inside);
        }
        if ui.input(|i| i.pointer.any_released()) && let Some(h) = egui::DragAndDrop::take_payload::<Held>(ui.ctx()) {
            let side = (at.x >= middle) as usize;
            match (rect.contains(at), h.from) {
                (true, None) => {
                    self.road.add(h.part, side);
                }
                (true, Some(from)) if from != side && h.part != Part::Middle => {
                    // (to the other side: put there first, so that the last lane can go across)
                    if self.road.add(h.part, side) {
                        self.road.remove(h.part, from);
                    }
                }
                (false, Some(from)) => self.take(h.part, from),
                _ => {}
            }
        }
    }

    fn take(&mut self, p: Part, side: usize) {
        self.error = (!self.road.remove(p, side)).then(|| tr("A road needs a lane").to_string());
    }

    fn numbers(&mut self, ui: &mut egui::Ui) {
        let r = &mut self.road;
        ui.horizontal_wrapped(|ui| {
            let mut number = |name: &str, v: &mut f64, range: std::ops::RangeInclusive<f64>| {
                ui.label(name);
                ui.add(egui::DragValue::new(v).range(range).speed(0.02).max_decimals(2).suffix(" m"));
            };
            number(Part::Car.label(), &mut r.lane, 2.5..=5.0);
            if r.halves.iter().any(|h| h.bike) {
                number(Part::Bike.label(), &mut r.bike, 1.0..=3.0);
            }
            if r.halves.iter().any(|h| h.parking) {
                number(Part::Parking.label(), &mut r.parking, 1.8..=3.0);
            }
            if r.halves.iter().any(|h| h.grass) {
                number(Part::Grass.label(), &mut r.grass, 0.5..=6.0);
            }
            if r.halves.iter().any(|h| h.walk) {
                number(Part::Walk.label(), &mut r.walk, 0.5..=8.0);
            }
            if r.middle {
                number(Part::Middle.label(), &mut r.strip, 0.5..=12.0);
            }
        });
        check(ui, &mut r.yellow, tr("Yellow line in the middle")).on_hover_text(tr("As in Brazil; else white"));
    }

    /// The road type written; its file.
    fn make(&self, ed: &mut Editor, roots: &Roots) -> anyhow::Result<String> {
        let (asphalt, paving) = crate::mapgen::catalogue::road_pictures(&roots.omsi);
        let asphalt = asphalt.ok_or_else(|| anyhow::anyhow!("{}", tr("No asphalt texture was found in the installation's Texture folder")))?;
        let looks = DesignLooks { paving: paving.unwrap_or_else(|| asphalt.clone()), asphalt, grass: crate::cjunction::template::grass(&roots.omsi), bus_word: crate::editor::line_tool::usual_word().into(), ..Default::default() };
        let left_hand = ed.doc.as_ref().is_some_and(|d| d.global.left_hand_traffic);
        crate::hot::own_change();
        let mut spec = crate::editor::road_of_section(&self.road.section(left_hand), &looks, roots, left_hand);
        // (named by what it is; "rn" ones are the map generator's own)
        spec.name = if self.name.trim().is_empty() { spec.name.replacen("rn ", "road ", 1) } else { self.name.trim().to_string() };
        anyhow::ensure!(!spec.file_stem().starts_with("rn_"), "{}", tr("Choose another name"));
        let there = omsi_cfg::resolve_path(&roots.content, &spec.rel(&roots.content));
        // (the maps' roads name their type: one of that name is not changed under them)
        let same = std::fs::read(&there).ok().map(|old| omsi_cfg::decode_text(&old).replace("\r\n", "\n") == spec.sli());
        anyhow::ensure!(same != Some(false), "{}", tr("There is a road type of that name already: choose another name"));
        let rel = spec.write(&roots.content)?;
        let lanes: BTreeMap<i32, LaneRules> = self.road.bus_paths().into_iter().map(|p| (p, LaneRules { vehicles: Some(Vehicles::BusesOnly), ..Default::default() })).collect();
        if !lanes.is_empty() {
            ed.road_styles.set_rules(&rel, TypeRules { lanes, ..Default::default() });
            ed.history.watch_built = ed.road_styles.wants_built();
            ed.road_styles.save(&roots.content)?;
        }
        Ok(rel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(r: &Road, left_hand: bool) -> crate::road_maker::RoadSpec {
        let roots = crate::doc::tests::scratch("road-parts");
        let looks = DesignLooks { bus_word: "BUS".into(), ..Default::default() };
        let s = crate::editor::road_of_section(&r.section(left_hand), &looks, &roots, left_hand);
        let _ = std::fs::remove_dir_all(&roots.content);
        s
    }

    #[test]
    fn parts_go_to_their_place_and_the_last_lane_stays() {
        let mut r = Road::default();
        assert!(r.add(Part::Grass, 1) && r.add(Part::Bus, 1) && r.add(Part::Parking, 0));
        let names: Vec<Part> = r.across().into_iter().map(|p| p.0).collect();
        assert_eq!(names, [Part::Walk, Part::Parking, Part::Car, Part::Car, Part::Bus, Part::Grass, Part::Walk]);
        assert!(!r.add(Part::Walk, 0), "it has one there");
        assert!(r.remove(Part::Walk, 1));
        assert!(!r.halves[1].grass, "the grass between kerb and footway goes with it");
        assert!(r.remove(Part::Car, 0) && r.remove(Part::Bus, 1));
        assert!(!r.remove(Part::Car, 1), "the last lane stays");
        r.middle = true;
        assert!(!r.across().iter().any(|p| p.0 == Part::Middle), "a one-way road has no strip between its ways");
    }

    /// The bus lane lies at the kerb, is painted there, and its `[path]` is the one kept for buses.
    #[test]
    fn a_bus_lane_is_the_one_at_the_kerb() {
        for left_hand in [false, true] {
            let mut r = Road::default();
            r.add(Part::Car, 1);
            r.add(Part::Bus, 0);
            r.add(Part::Bus, 1);
            let s = spec(&r, left_hand);
            assert_eq!((s.lanes_back, s.lanes_fwd), (2, 3));
            let (l, rr) = s.edges();
            let mut signs: Vec<f32> = s.strips.iter().filter(|s| matches!(s.sign, Some(crate::road_strips::Sign::Word(_)))).map(|s| (s.lane + s.kerb) / 2.0).collect();
            signs.sort_by(f32::total_cmp);
            assert!(signs.len() == 2 && (signs[0] - (l + 1.625)).abs() < 1e-3 && (signs[1] - (rr - 1.625)).abs() < 1e-3, "{left_hand}: {signs:?} in {l}..{rr}");
            // (the .sli's paths, in its order: where the two kept for buses are)
            let text = s.sli();
            let paths: Vec<f32> = text.split("[path]\n").skip(1).map(|p| p.lines().nth(1).unwrap().parse().unwrap()).collect();
            let kept = r.bus_paths();
            assert!(kept.len() == 2 && (paths[kept[0] as usize] - signs[0]).abs() < 1e-3 && (paths[kept[1] as usize] - signs[1]).abs() < 1e-3, "{kept:?} of {paths:?}");
        }
    }

    #[test]
    fn strips_beside_the_lanes_are_part_of_the_roadway() {
        let mut r = Road::default();
        r.add(Part::Bike, 1);
        r.add(Part::Parking, 1);
        r.add(Part::Middle, 0);
        let s = spec(&r, false);
        assert!((s.shoulder[1] - 3.7).abs() < 1e-5 && s.shoulder[0] == 0.0 && (s.median - 2.0).abs() < 1e-6);
        assert_eq!(s.strips.len(), 2);
        assert!((s.total_width() as f64 - r.across().iter().map(|p| r.width(p.0)).sum::<f64>()).abs() < 1e-3, "as wide as the picture shows it");
    }
}
