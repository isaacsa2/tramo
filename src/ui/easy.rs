//! The Easy mode: the map over the whole window, what to build in a bar at the bottom and its
//! pictures in a tray above it, as city builders have it. The tools are the same ones the
//! Advanced mode has, on the same map; one can change between the two at any moment.

use std::time::Instant;

use super::*;

/// What the bottom bar offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Tab {
    #[default]
    Select,
    Roads,
    Buildings,
    Nature,
    Stops,
    Ground,
    Water,
    Paint,
    Land,
    Bulldozer,
}

impl Tab {
    pub const ALL: [Tab; 10] = [Tab::Select, Tab::Roads, Tab::Buildings, Tab::Nature, Tab::Stops, Tab::Ground, Tab::Water, Tab::Paint, Tab::Land, Tab::Bulldozer];

    fn label(self) -> &'static str {
        match self {
            Tab::Select => tr("Select"),
            Tab::Roads => tr("Roads"),
            Tab::Buildings => tr("Buildings"),
            Tab::Nature => tr("Nature"),
            Tab::Stops => tr("Stops"),
            Tab::Ground => tr("Ground"),
            Tab::Water => tr("Water"),
            Tab::Paint => tr("Paint"),
            Tab::Land => tr("Land"),
            Tab::Bulldozer => tr("Bulldozer"),
        }
    }

    fn icon(self) -> Icon {
        match self {
            Tab::Select => Icon::Select,
            Tab::Roads => Icon::Road,
            Tab::Buildings => Icon::House,
            Tab::Nature => Icon::Forest,
            Tab::Stops => Icon::Bus,
            Tab::Ground => Icon::Terrain,
            Tab::Water => Icon::Drop,
            Tab::Paint => Icon::Paint,
            Tab::Land => Icon::Tiles,
            Tab::Bulldozer => Icon::Bulldozer,
        }
    }

    /// The key of its button: 1 to 9 and 0 in the bar's order, B for the bulldozer.
    pub fn of_key(k: winit::keyboard::KeyCode) -> Option<Tab> {
        use winit::keyboard::KeyCode::{Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, KeyB};
        if k == KeyB {
            return Some(Tab::Bulldozer);
        }
        [Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0].iter().position(|d| *d == k).map(|i| Tab::ALL[i])
    }

    fn tool(self) -> Tool {
        match self {
            Tab::Select | Tab::Bulldozer => Tool::Select,
            Tab::Roads => Tool::Roads,
            Tab::Buildings | Tab::Nature => Tool::Objects,
            Tab::Stops => Tool::Logic,
            Tab::Ground | Tab::Water => Tool::Terrain,
            Tab::Paint => Tool::Paint,
            Tab::Land => Tool::Tiles,
        }
    }

    /// The tab a tool chosen by its key belongs to (None: the Easy mode has none for it).
    fn of(ed: &Editor) -> Option<Tab> {
        Some(match ed.tool {
            Tool::Select if ed.bulldozer => Tab::Bulldozer,
            Tool::Select => Tab::Select,
            Tool::Roads => Tab::Roads,
            Tool::Objects => Tab::Buildings,
            Tool::Logic => Tab::Stops,
            Tool::Terrain if ed.terrain_mode == TerrainMode::Water => Tab::Water,
            Tool::Terrain => Tab::Ground,
            Tool::Paint => Tab::Paint,
            Tool::Tiles => Tab::Land,
            Tool::Traffic => return None,
        })
    }
}

/// How a street is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lay {
    Road,
    Grid,
    Ring,
    Bay,
    Brush,
    Lines,
}

#[derive(Default)]
pub struct Easy {
    /// Where the map ends and the tray (or the dock) begins; none in the Advanced mode.
    pub tray_top: Option<f32>,
    /// The map is worked with fingers now, not with a mouse.
    pub fingers: bool,
    pub tab: Tab,
    /// The narrower choice under a tab (the chips), a number for each.
    chip: HashMap<Tab, usize>,
    search: String,
    /// What was chosen last under each tab.
    picked: HashMap<Tab, String>,
    /// The tray's pictures: what they were listed for, and which assets they are.
    listed: Option<(Tab, usize, String, usize, usize)>,
    list: Vec<usize>,
    /// How many of them, the first ones, are on the map already.
    on_map: usize,
    /// The map as it was when they were put in order, and when that was.
    ordered: Option<(PathBuf, u64, Instant)>,
    /// The tray stands at its beginning (else its order is left as it is under the hand).
    at_start: bool,
    /// The bus stops were just opened: the usual one is taken up, so that one click places it.
    take_stop: bool,
}

/// The words of a building's folder or name: content has no kinds of its own for them.
const BUILDING: [&str; 25] = [
    "build", "haus", "haeus", "house", "geb", "wohn", "church", "kirche", "school", "schule", "hotel", "office", "shop", "laden", "villa", "tower", "turm", "halle", "garage", "station", "bahnhof", "predio", "casa", "block",
    "home",
];
const STREET: [&str; 24] = [
    "lamp", "latern", "light", "schild", "sign", "strass", "street", "poller", "bank", "bench", "ampel", "traffic", "fence", "zaun", "muell", "trash", "shelter", "mast", "pole", "kiosk", "barrier", "briefk", "hydrant", "deco",
];

fn has(a: &crate::library::Asset, words: &[&str]) -> bool {
    words.iter().any(|w| a.haystack.contains(w))
}

/// The chips under a tab.
fn chips(tab: Tab) -> Vec<&'static str> {
    match tab {
        Tab::Roads => vec![tr("Roads"), tr("Tracks"), tr("Footpaths"), tr("Fences and walls")],
        Tab::Buildings => vec![tr("Buildings"), tr("Street furniture"), tr("Everything")],
        Tab::Stops => vec![tr("Bus stops"), tr("Start points"), tr("Car parks")],
        _ => Vec::new(),
    }
}

fn belongs(a: &crate::library::Asset, tab: Tab, chip: usize) -> bool {
    match (tab, chip) {
        (Tab::Roads, 0) => a.category == Category::Roads,
        (Tab::Roads, 1) => a.category == Category::Tracks,
        (Tab::Roads, 2) => a.category == Category::Paths,
        (Tab::Roads, _) => a.category == Category::Decoration,
        (Tab::Buildings, 0) => a.category == Category::Objects && !a.lamp && has(a, &BUILDING) && !has(a, &STREET),
        (Tab::Buildings, 1) => a.category == Category::Objects && (a.lamp || has(a, &STREET)),
        (Tab::Buildings, _) => a.category == Category::Objects,
        (Tab::Nature, _) => a.category == Category::Trees,
        (Tab::Stops, 0) => a.is_bus_stop,
        (Tab::Stops, 1) => a.is_entry_point,
        (Tab::Stops, _) => a.is_car_park,
        _ => false,
    }
}

impl Easy {
    fn chip(&self) -> usize {
        self.chip.get(&self.tab).copied().unwrap_or(0)
    }

    /// A tab pressed: its tool taken up as it was left.
    pub(crate) fn go(&mut self, tab: Tab, ed: &mut Editor) {
        self.tab = tab;
        ed.cancel();
        ed.set_tool(tab.tool());
        ed.bulldozer = tab == Tab::Bulldozer;
        if tab == Tab::Bulldozer {
            ed.select(None);
        }
        self.take_up(ed);
    }

    fn take_up(&mut self, ed: &mut Editor) {
        match self.tab {
            Tab::Buildings | Tab::Nature => {
                ed.object_type = self.picked.get(&self.tab).cloned();
                ed.plant_brush = self.tab == Tab::Nature;
                ed.plant_erase = false;
                ed.plant_area = false;
                ed.plant_line = false;
                ed.plant_mix.clear();
            }
            Tab::Stops => {
                ed.set_logic([LogicMode::Stops, LogicMode::Start, LogicMode::Parking][self.chip().min(2)]);
                ed.object_type = None;
                self.take_stop = self.chip() == 0;
            }
            Tab::Water => {
                ed.terrain_mode = TerrainMode::Water;
            }
            Tab::Ground if ed.terrain_mode == TerrainMode::Water => ed.terrain_mode = TerrainMode::Raise,
            _ => {}
        }
    }

    fn list(&mut self, lib: &Library, st_fav: &[String], recent: &[String], doc: Option<&crate::doc::Document>) {
        let key = (self.tab, self.chip(), crate::i18n::plain(self.search.trim()), lib.assets.len(), st_fav.len());
        let map = doc.map(|d| (d.dir.clone(), d.content_rev())).unwrap_or_default();
        let same_map = self.ordered.as_ref().is_some_and(|(dir, rev, at)| *dir == map.0 && (*rev == map.1 || !self.at_start || at.elapsed().as_secs() < 2));
        if self.listed.as_ref() == Some(&key) && same_map {
            return;
        }
        let used = doc.map(|d| uses(d, self.tab == Tab::Roads)).unwrap_or_default();
        let words: Vec<&str> = key.2.split_whitespace().collect();
        let mut v: Vec<usize> = lib.assets.iter().enumerate().filter(|(_, a)| belongs(a, key.0, key.1) && words.iter().all(|w| a.haystack.contains(w))).map(|(i, _)| i).collect();
        // (what the map is made of first, the most used before the others; then what was taken
        // up lately and the starred, else as the catalogue has them: by folder and name)
        let count = |i: usize| used.get(&lib.assets[i].rel.to_lowercase()).copied().unwrap_or(0);
        v.sort_by_cached_key(|i| {
            let rel = &lib.assets[*i].rel;
            let lately = recent.iter().position(|r| r.eq_ignore_ascii_case(rel)).unwrap_or(usize::MAX);
            (std::cmp::Reverse(count(*i)), lately, !st_fav.iter().any(|f| f.eq_ignore_ascii_case(rel)))
        });
        self.on_map = v.iter().take_while(|i| count(**i) > 0).count();
        self.list = v;
        self.listed = Some(key);
        self.ordered = Some((map.0, map.1, Instant::now()));
    }

    /// The stop to place without choosing one: the one chosen last, the one the map uses most,
    /// the game's own, or the first there is.
    fn usual_stop(&self, lib: &Library) -> Option<String> {
        let listed = |rel: &str| self.list.iter().filter_map(|i| lib.assets.get(*i)).find(|a| a.rel.eq_ignore_ascii_case(rel));
        let first = self.list.first().and_then(|i| lib.assets.get(*i));
        self.picked.get(&Tab::Stops).and_then(|r| listed(r)).or(first.filter(|_| self.on_map > 0)).or_else(|| listed("Sceneryobjects\\Generic\\bus_stop.sco")).or(first).map(|a| a.rel.clone())
    }
}

/// How often each road type (`roads`) or object stands on the map, by its file in lower case.
fn uses(doc: &crate::doc::Document, roads: bool) -> HashMap<String, usize> {
    let mut n: HashMap<&str, usize> = HashMap::new();
    for t in doc.tiles.values() {
        if roads {
            t.tile.splines.iter().filter(|s| !s.deleted).for_each(|s| *n.entry(s.file.as_str()).or_default() += 1);
        } else {
            t.tile.objects.iter().for_each(|o| *n.entry(o.file.as_str()).or_default() += 1);
        }
    }
    let mut out: HashMap<String, usize> = HashMap::new();
    for (f, k) in n {
        *out.entry(f.to_lowercase()).or_default() += k;
    }
    out
}

/// The room a round corner takes, a floating card's frame.
fn card_frame() -> Frame {
    let p = pal();
    Frame::new()
        .fill(p.panel)
        .stroke(Stroke::new(1.0, p.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(8))
        .shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: p.shadow })
}

/// Two or more choices side by side, one of them on.
fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, now: T, all: &[(T, Option<Icon>, &str)]) -> Option<T> {
    let mut chosen = None;
    Frame::new().fill(pal().field).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(3)).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // (at the right end of a bar things are laid from right to left)
            let backwards = ui.layout().prefer_right_to_left();
            for i in 0..all.len() {
                let (v, icon, text) = &all[if backwards { all.len() - 1 - i } else { i }];
                if pill(ui, *icon, text, *v == now, 28.0).clicked() && *v != now {
                    chosen = Some(*v);
                }
            }
        });
    });
    chosen
}

pub(super) fn pill(ui: &mut egui::Ui, icon: Option<Icon>, text: &str, on: bool, height: f32) -> egui::Response {
    let p = pal();
    let color = if on { p.accent } else { p.text };
    let galley = ui.painter().layout_no_wrap(text.to_string(), egui::FontId::proportional(13.0), color);
    let left = if icon.is_some() { 24.0 } else { 0.0 };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(galley.size().x + left + 20.0, height), Sense::click());
    let fill = if on { p.pressed } else if resp.hovered() { p.hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, CornerRadius::same(6), fill);
    if let Some(i) = icon {
        icons::paint(ui.painter(), i, egui::pos2(rect.left() + 19.0, rect.center().y), 18.0, color);
    }
    let y = rect.center().y - galley.size().y * 0.5;
    ui.painter().galley(egui::pos2(rect.left() + 10.0 + left, y), galley, color);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, text));
    resp
}

/// The Advanced mode's panels leave no map to see on a window narrower than this (a phone).
const ROOM: f32 = 820.0;

/// Whether the Easy mode's screen is the one to show.
pub(super) fn shown(root: &egui::Ui, prefs: &Prefs) -> bool {
    prefs.easy() || root.max_rect().width() < ROOM
}

/// The Easy | Advanced switch, the same in both modes' top bars.
pub(super) fn mode_switch(ui: &mut egui::Ui, easy: bool, actions: &mut Vec<Action>) {
    let all = [(true, tr("Easy")), (false, tr("Advanced"))];
    let backwards = ui.layout().prefer_right_to_left();
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        ui.horizontal(|ui| {
            for i in 0..2 {
                let (e, text) = all[if backwards { 1 - i } else { i }];
                if pill(ui, None, text, e == easy, 24.0).clicked() && e != easy {
                    actions.push(Action::SetEasy(e));
                }
            }
        });
    });
}

fn round_button(ui: &mut egui::Ui, icon: Icon, tip: String, enabled: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(34.0), if enabled { Sense::click() } else { Sense::hover() });
    let p = pal();
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(8), p.hover);
    }
    icons::paint(ui.painter(), icon, rect.center(), 21.0, if enabled { p.text } else { p.text_off });
    resp.on_hover_text(tip).clicked()
}

fn top_bar(root: &mut egui::Ui, st: &mut UiState, ed: &mut Editor, f: super::quick_bar::BarFacts, prefs: &Prefs, actions: &mut Vec<Action>) {
    use crate::controls::{key_hint, Cmd};
    let p = pal();
    let root_width = root.max_rect().width();
    egui::Panel::top("easy top").exact_size(48.0).frame(Frame::new().fill(p.bar).inner_margin(Margin::symmetric(10, 0)).stroke(Stroke::new(1.0, p.border))).show(root, |ui| {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.menu_button(Icon::Menu.text(21.0), |ui| {
                if menu_item(ui, Icon::NewFile, tr("New map…"), "", true) {
                    st.new_map = Some(Default::default());
                }
                if menu_item(ui, Icon::Open, tr("Open map…"), "", true) {
                    actions.push(Action::OpenDialog);
                }
                if menu_item(ui, Icon::Import, tr("Import assets…"), "", true) {
                    actions.push(Action::Import);
                }
                if menu_item(ui, Icon::Share, tr("Export map for sharing…"), "", true) {
                    actions.push(Action::Export);
                }
                if menu_item(ui, Icon::Bus, tr("For openOMSI…"), "", true) {
                    actions.push(Action::MapExtras);
                }
                if menu_item(ui, Icon::People, tr("Multiplayer…"), "", true) {
                    actions.push(Action::Multiplayer);
                }
                ui.separator();
                if menu_item(ui, Icon::Public, tr("Generate the map from OpenStreetMap…"), "", true) {
                    actions.push(Action::MapGen);
                }
                if menu_item(ui, Icon::Bus, tr("New bus line…"), "", true) {
                    actions.push(Action::NewLine);
                }
                if menu_item(ui, Icon::Route, tr("Lines and timetable…"), "", true) {
                    actions.push(Action::OpenLines);
                }
                if menu_item(ui, Icon::Check, tr("Check map…"), "", true) {
                    st.check.open = true;
                    st.check.issues = None;
                }
                ui.separator();
                lang_menu(ui, actions);
                if menu_item(ui, Icon::Settings, tr("Settings…"), "", true) {
                    st.help_open = true;
                }
                ui.separator();
                if menu_item(ui, Icon::Close, tr("Close map"), "", true) {
                    actions.push(Action::Close);
                }
                if menu_item(ui, Icon::Logout, tr("Quit"), "", true) {
                    actions.push(Action::Quit);
                }
            });
            let dirty = ed.doc.as_ref().is_some_and(|d| d.is_dirty());
            if round_button(ui, Icon::Save, format!("{}{}", tr("Save"), key_hint(Cmd::Save)), dirty) {
                actions.push(Action::Save);
            }
            let undo = ed.history.undo_label().map(|l| format!(": {l}")).unwrap_or_default();
            if round_button(ui, Icon::Undo, format!("{}{}{undo}", tr("Undo"), key_hint(Cmd::Undo)), f.can_undo) {
                actions.push(Action::Undo);
            }
            if round_button(ui, Icon::Redo, format!("{}{}", tr("Redo"), key_hint(Cmd::Redo)), f.can_redo) {
                actions.push(Action::Redo);
            }
            if ui.available_width() > 520.0 {
                ui.add_space(8.0);
                if let Some(d) = &ed.doc {
                    ui.label(RichText::new(d.display_name()).strong().color(p.text_strong));
                    if dirty {
                        ui.label(RichText::new(tr("not saved")).small().color(p.text_dim));
                    }
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let running = crate::drive::running();
                let (icon, text) = if running { (Icon::Stop, tr("Close")) } else { (Icon::Play, tr("Test drive")) };
                let r = ui.scope(|ui| {
                    if f.game_found {
                        ui.visuals_mut().override_text_color = Some(theme::ink_on(p.accent));
                    }
                    let b = egui::Button::new(icons::labelled(icon, text)).min_size(Vec2::new(0.0, 32.0));
                    ui.add_enabled(f.game_found || running, if f.game_found { b.fill(p.accent) } else { b })
                });
                if r.inner.on_disabled_hover_text(tr("openOMSI was not found: install it to test maps")).clicked() {
                    actions.push(Action::Play);
                }
                if root_width >= ROOM {
                    ui.add_space(6.0);
                    mode_switch(ui, prefs.easy(), actions);
                }
            });
        });
    });
}

/// The bottom bar.
fn dock(ctx: &egui::Context, view: egui::Rect, st: &mut UiState, ed: &mut Editor) -> f32 {
    // (the buttons, the line before the bulldozer and the gaps; a narrow window scrolls them)
    let side = (view.width() - 40.0).max(100.0).min(Tab::ALL.len() as f32 * 74.0 + 13.0);
    let r = egui::Area::new(Id::new("easy dock")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(egui::pos2(view.center().x, view.bottom() - 12.0)).show(ctx, |ui| {
        card_frame().show(ui, |ui| {
            ui.set_width(side);
            egui::ScrollArea::horizontal().id_salt("easy tabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for t in Tab::ALL {
                        if t == Tab::Bulldozer {
                            ui.add_space(3.0);
                            let (line, _) = ui.allocate_exact_size(Vec2::new(1.0, 52.0), Sense::hover());
                            ui.painter().rect_filled(line.shrink2(Vec2::new(0.0, 8.0)), 0, pal().border);
                            ui.add_space(3.0);
                        }
                        let n = Tab::ALL.iter().position(|a| *a == t).unwrap_or(0);
                        if tab_button(ui, t, st.easy.tab == t).on_hover_text(format!("{} ({})", t.label(), (n + 1) % 10)).clicked() {
                            st.easy.go(t, ed);
                        }
                    }
                });
            });
        });
    });
    r.response.rect.top()
}

fn tab_button(ui: &mut egui::Ui, t: Tab, on: bool) -> egui::Response {
    let p = pal();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(72.0, 54.0), Sense::click());
    let fill = if on { p.pressed } else if resp.hovered() { p.hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    let color = if on { p.accent } else { p.text };
    icons::paint(ui.painter(), t.icon(), egui::pos2(rect.center().x, rect.top() + 20.0), 25.0, color);
    ui.painter().text(egui::pos2(rect.center().x, rect.bottom() - 12.0), egui::Align2::CENTER_CENTER, t.label(), egui::FontId::proportional(11.0), if on { p.accent } else { p.text_dim });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, t.label()));
    resp
}

/// What a tray needs besides the state: the catalogue and its pictures.
pub(super) struct Shelf<'a> {
    pub lib: &'a Library,
    pub thumbs: &'a HashMap<String, Option<Thumb>>,
    pub wanted: &'a mut Vec<(String, bool)>,
    pub swatches: &'a HashMap<String, egui::TextureHandle>,
    pub wanted_swatches: &'a mut Vec<String>,
}

fn tray(ctx: &egui::Context, view: egui::Rect, above: f32, st: &mut UiState, ed: &mut Editor, shelf: &mut Shelf, actions: &mut Vec<Action>) -> Option<f32> {
    let tab = st.easy.tab;
    if matches!(tab, Tab::Select | Tab::Bulldozer) {
        return None;
    }
    let width = (view.width() - 24.0).min(1080.0) - 16.0;
    let r = egui::Area::new(Id::new("easy tray")).order(egui::Order::Middle).pivot(egui::Align2::CENTER_BOTTOM).fixed_pos(egui::pos2(view.center().x, above - 8.0)).show(ctx, |ui| {
        card_frame().show(ui, |ui| {
            match tab {
                Tab::Ground | Tab::Water | Tab::Land => ui.set_max_width(width),
                _ => ui.set_width(width),
            }
            match tab {
                Tab::Roads => {
                    row(ui, |ui| {
                        road_ways(ui, st, ed, shelf.lib);
                        if ui.button(icons::labelled(Icon::Construction, tr("Build a road from its parts…"))).clicked() {
                            actions.push(Action::RoadParts);
                        }
                        chip_row(ui, st, ed);
                        search(ui, st);
                    });
                    if ed.line_tool.on {
                        super::draw_bar::line_options(ui, ed);
                    }
                    if ed.drawing_viaduct() {
                        row(ui, |ui| crate::ui_edit::viaduct_options(ui, ed));
                    }
                    pictures(ui, st, ed, shelf, actions);
                }
                Tab::Buildings | Tab::Nature | Tab::Stops => {
                    row(ui, |ui| {
                        super::place_options::button(ui, ed, true);
                        chip_row(ui, st, ed);
                        match tab {
                            Tab::Nature => brush_choice(ui, ed),
                            Tab::Stops if st.easy.chip() == 0 => {
                                check(ui, &mut ed.stop_both_sides, tr("On both sides of the road"));
                                if ui.button(icons::labelled(Icon::Bus, tr("New bus line…"))).on_hover_text(tr("Click the stops, and the way back, the times and the buses are made for you")).clicked() {
                                    actions.push(Action::NewLine);
                                }
                            }
                            _ => {}
                        }
                        if tab != Tab::Nature && ui.button(icons::labelled(Icon::Construction, tr("Build your own…"))).on_hover_text(tr("A shelter or a station put together on a grid: floor, walls, doors, windows and a roof")).clicked() {
                            actions.push(Action::Construct(crate::ui_construct::Ask::Toggle));
                        }
                        search(ui, st);
                    });
                    pictures(ui, st, ed, shelf, actions);
                }
                Tab::Ground => {
                    let all: Vec<_> = [TerrainMode::Raise, TerrainMode::Lower, TerrainMode::Smooth, TerrainMode::Flatten, TerrainMode::Ramp].map(|m| (m, Some(m.icon()), m.label())).to_vec();
                    row(ui, |ui| {
                        if let Some(m) = segmented(ui, ed.terrain_mode, &all) {
                            ed.terrain_mode = m;
                        }
                    });
                    sliders(ui, ed, true);
                }
                Tab::Water => {
                    row(ui, |ui| {
                        let all = WaterShape::ALL.map(|s| (s, Some(s.icon()), s.label()));
                        if let Some(s) = segmented(ui, ed.water_shape, &all) {
                            ed.water_shape = s;
                            ed.water_pts.clear();
                        }
                        if ed.water_shape == WaterShape::Remove {
                            return super::left_panel::take_water(ui, ed, actions);
                        }
                        ui.label(tr("Depth"));
                        ui.add(egui::Slider::new(&mut ed.water_depth, 0.5..=10.0).fixed_decimals(1).suffix(" m"));
                        if ed.water_shape == WaterShape::River {
                            ui.label(tr("Width"));
                            ui.add(egui::Slider::new(&mut ed.river_width, 3.0..=120.0).fixed_decimals(0).suffix(" m"));
                        }
                    });
                }
                Tab::Paint => {
                    paints(ui, st, ed, shelf);
                    sliders(ui, ed, true);
                }
                Tab::Land => {
                    row(ui, |ui| {
                        ui.label(tr("Click beside the map to add a piece of land, 300 × 300 m."));
                        if ui.button(icons::labelled(Icon::Add, tr("Land all round the map"))).clicked() {
                            let added = ed.grow_map();
                            ed.toast(format!("{} {added}", tr("Tiles added:")));
                        }
                        generate_tick(ui, ed);
                    });
                }
                Tab::Select | Tab::Bulldozer => {}
            }
        });
    });
    Some(r.response.rect.top())
}

/// The setting that new land is generated by itself.
pub fn generate_tick(ui: &mut egui::Ui, ed: &mut Editor) {
    check(ui, &mut ed.generate_new, tr("Generate new land from OpenStreetMap")).on_hover_text(tr("Streets, buildings and the rest of the real place are made on each piece of land added, joined to the streets that are there. The map must have its place on Earth (Map → Satellite, terrain and OSM)"));
}

/// A row of choices: scrolled sideways where the window is too narrow for all of them.
fn row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let id = ui.next_auto_id();
    egui::ScrollArea::horizontal().id_salt(id).show(ui, |ui| ui.horizontal(|ui| add(ui)));
}

fn chip_row(ui: &mut egui::Ui, st: &mut UiState, ed: &mut Editor) {
    let names = chips(st.easy.tab);
    if names.is_empty() {
        return;
    }
    let all: Vec<_> = names.iter().enumerate().map(|(i, n)| (i, None, *n)).collect();
    if let Some(i) = segmented(ui, st.easy.chip(), &all) {
        let tab = st.easy.tab;
        st.easy.chip.insert(tab, i);
        if tab == Tab::Stops {
            st.easy.take_up(ed);
        }
    }
}

fn search(ui: &mut egui::Ui, st: &mut UiState) {
    ui.add(egui::TextEdit::singleline(&mut st.easy.search).desired_width(150.0).margin(Margin::symmetric(8, 6)).hint_text(tr("Search")));
}

fn sliders(ui: &mut egui::Ui, ed: &mut Editor, strength: bool) {
    row(ui, |ui| {
        ui.label(tr("Size"));
        ui.add(egui::Slider::new(&mut ed.brush_radius, 3.0..=150.0).suffix(" m").fixed_decimals(0).logarithmic(true));
        if strength && ed.terrain_mode != TerrainMode::Ramp {
            ui.label(tr("Strength"));
            ui.add(egui::Slider::new(&mut ed.brush_strength, 0.05..=1.0).fixed_decimals(2));
        }
    });
}

fn brush_choice(ui: &mut egui::Ui, ed: &mut Editor) {
    let all = [(true, Some(Icon::Brush), tr("Brush")), (false, Some(Icon::Tree), tr("One by one"))];
    if let Some(b) = segmented(ui, ed.plant_brush, &all) {
        ed.plant_brush = b;
    }
    if ed.plant_brush {
        ui.label(tr("Size"));
        ui.add(egui::Slider::new(&mut ed.brush_radius, 3.0..=150.0).suffix(" m").fixed_decimals(0).logarithmic(true));
    }
}

/// Along the cursor, a grid of blocks, a roundabout, a bus bay.
fn road_ways(ui: &mut egui::Ui, st: &UiState, ed: &mut Editor, lib: &Library) {
    if st.easy.chip() != 0 {
        ed.street_grid.on = false;
        ed.roundabout = false;
        ed.bus_pocket = false;
        ed.road_brush.on = false;
        ed.line_tool.on = false;
        return;
    }
    let now = if ed.street_grid.on {
        Lay::Grid
    } else if ed.roundabout {
        Lay::Ring
    } else if ed.bus_pocket {
        Lay::Bay
    } else if ed.road_brush.on {
        Lay::Brush
    } else if ed.line_tool.on {
        Lay::Lines
    } else {
        Lay::Road
    };
    let all = [
        (Lay::Road, Some(Icon::Route), tr("Road")),
        (Lay::Grid, Some(Icon::Grid), trc("city blocks", "Blocks")),
        (Lay::Ring, Some(Icon::Roundabout), tr("Roundabout")),
        (Lay::Bay, Some(Icon::Bus), tr("Bus bay")),
        (Lay::Brush, Some(Icon::Brush), tr("Change roads")),
        (Lay::Lines, Some(Icon::Edit), tr("Paint lines")),
    ];
    if let Some(l) = segmented(ui, now, &all) {
        ed.cancel();
        ed.street_grid.on = l == Lay::Grid;
        ed.roundabout = l == Lay::Ring;
        ed.bus_pocket = l == Lay::Bay;
        ed.road_brush.on = l == Lay::Brush;
        ed.line_tool.on = l == Lay::Lines;
        ed.fork_tool = false;
        ed.multi.on = false;
        // (a ring goes one way round: a road type that does, when there is one)
        if l == Lay::Ring && !ed.road_type.as_deref().and_then(|r| lib.find(r)).is_some_and(one_way) {
            if let Some(a) = lib.assets.iter().find(|a| a.category == Category::Roads && one_way(a)) {
                ed.road_type = Some(a.rel.clone());
            }
        }
    }
    if now == Lay::Road {
        super::draw_bar::modes(ui, ed, false, false);
        super::draw_bar::free_button(ui, ed, true);
        super::place_options::button(ui, ed, true);
        crate::ui_edit::viaduct_tick(ui, ed);
    }
    if now == Lay::Brush {
        super::draw_bar::brush_changes(ui, ed);
    }
    if ed.street_grid.on {
        let (w, d) = &mut ed.street_grid.block;
        ui.label(tr("Block"));
        ui.add(egui::DragValue::new(w).range(30.0..=300.0).speed(1.0).fixed_decimals(0).suffix(" m"));
        ui.label("×");
        ui.add(egui::DragValue::new(d).range(30.0..=300.0).speed(1.0).fixed_decimals(0).suffix(" m"));
    }
}

/// Whether every car lane of a road runs the same way.
fn one_way(a: &crate::library::Asset) -> bool {
    let mut ways = a.spline_paths.iter().filter(|p| p.0 == 0).map(|p| p.1);
    match ways.next() {
        Some(first) if first != 2 => ways.all(|w| w == first),
        _ => false,
    }
}

const CARD: Vec2 = Vec2::new(96.0, 96.0);

/// A picture to pick with its name under it.
fn picture_card(ui: &mut egui::Ui, rect: egui::Rect, id: Id, on: bool, name: &str, paint: impl FnOnce(&mut egui::Ui, egui::Rect)) -> egui::Response {
    let p = pal();
    let resp = ui.interact(rect, id, Sense::click());
    let fill = if on { p.pressed } else if resp.hovered() { p.hover } else { p.field };
    ui.painter().rect_filled(rect, CornerRadius::same(8), fill);
    let side = 62.0;
    paint(ui, egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + 6.0 + side * 0.5), Vec2::splat(side)));
    let mut job = egui::text::LayoutJob::simple(name.to_string(), egui::FontId::proportional(11.0), if on { p.text_strong } else { p.text }, rect.width() - 8.0);
    job.wrap.max_rows = 2;
    job.halign = Align::Center;
    let g = ui.painter().layout_job(job);
    let y = rect.bottom() - 4.0 - g.size().y.min(24.0);
    ui.painter().with_clip_rect(rect).galley(egui::pos2(rect.center().x, y), g, p.text);
    if on {
        ui.painter().rect_stroke(rect, CornerRadius::same(8), Stroke::new(2.0, p.accent), egui::StrokeKind::Inside);
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, name));
    resp
}

/// The tray's row of pictures: only those in sight are laid out, however long the catalogue.
fn pictures(ui: &mut egui::Ui, st: &mut UiState, ed: &mut Editor, shelf: &mut Shelf, actions: &mut Vec<Action>) {
    let lib = shelf.lib;
    st.easy.list(lib, &st.favourites, &st.recent_assets, ed.doc.as_ref());
    if st.easy.list.is_empty() {
        let why = if lib.scanning {
            tr("Reading the content of OMSI 2…")
        } else if st.easy.search.trim().is_empty() {
            tr("Nothing of this kind in the content yet: try another group, or import some")
        } else {
            tr("Nothing found: try fewer letters")
        };
        ui.add_space(6.0);
        ui.label(RichText::new(why).color(pal().text_dim));
        ui.add_space(6.0);
        return;
    }
    if std::mem::take(&mut st.easy.take_stop) && ed.object_type.is_none() {
        ed.object_type = st.easy.usual_stop(lib);
        ed.place_heading = 0.0;
    }
    let spline = st.easy.tab == Tab::Roads;
    let chosen = if spline { ed.road_type.clone() } else { ed.object_type.clone() };
    let list = std::mem::take(&mut st.easy.list);
    let on_map = st.easy.on_map;
    let gap = 6.0;
    let total = list.len() as f32 * (CARD.x + gap) - gap;
    let mut picked: Option<String> = None;
    egui::ScrollArea::horizontal().id_salt(("easy pictures", st.easy.tab.label(), st.easy.chip())).auto_shrink([false, true]).show_viewport(ui, |ui, seen| {
        let (whole, _) = ui.allocate_exact_size(Vec2::new(total, CARD.y), Sense::hover());
        st.easy.at_start = seen.min.x < CARD.x;
        let first = (seen.min.x / (CARD.x + gap)).floor().max(0.0) as usize;
        // (a line where what the map uses ends and the rest of the content begins)
        if on_map > 0 && on_map < list.len() {
            let x = whole.min.x + on_map as f32 * (CARD.x + gap) - gap * 0.5;
            ui.painter().vline(x, whole.y_range().shrink(6.0), Stroke::new(2.0, pal().accent));
        }
        let last = ((seen.max.x / (CARD.x + gap)).ceil().max(0.0) as usize).min(list.len());
        for (n, i) in list.iter().enumerate().take(last).skip(first) {
            let Some(a) = lib.assets.get(*i) else { continue };
            let at = whole.min + Vec2::new(n as f32 * (CARD.x + gap), 0.0);
            let on = chosen.as_deref().is_some_and(|c| c.eq_ignore_ascii_case(&a.rel));
            let r = picture_card(ui, egui::Rect::from_min_size(at, CARD), Id::new(("easy", &a.rel)), on, &a.name, |ui, img| match shelf.thumbs.get(&a.rel.to_lowercase()) {
                Some(Some(t)) => {
                    egui::Image::new((t.id, img.size())).corner_radius(CornerRadius::same(5)).paint_at(ui, img);
                }
                Some(None) => icons::paint(ui.painter(), a.category.icon(), img.center(), 28.0, pal().text_off),
                None => {
                    shelf.wanted.push((a.rel.clone(), spline));
                    icons::paint(ui.painter(), a.category.icon(), img.center(), 28.0, pal().text_off);
                }
            });
            let about = if n < on_map { format!("{}\n{}", a.rel, tr("Used on this map")) } else { a.rel.clone() };
            if r.on_hover_text(about).clicked() {
                picked = Some(a.rel.clone());
            }
        }
    });
    st.easy.list = list;
    if let Some(rel) = picked {
        actions.push(Action::UsedAsset(rel.clone()));
        st.easy.picked.insert(st.easy.tab, rel.clone());
        if spline {
            ed.road_type = Some(rel);
        } else {
            ed.object_type = Some(rel);
            ed.place_heading = 0.0;
        }
    }
}

/// The map's ground layers as pictures to paint with.
fn paints(ui: &mut egui::Ui, st: &mut UiState, ed: &mut Editor, shelf: &mut Shelf) {
    let layers: Vec<String> = ed.doc.as_ref().map(|d| d.global.ground_textures.iter().map(|g| g.texture.clone()).collect()).unwrap_or_default();
    egui::ScrollArea::horizontal().id_salt("easy paints").auto_shrink([false, true]).show(ui, |ui| {
        ui.horizontal(|ui| {
            for (i, t) in layers.iter().enumerate() {
                let name = t.rsplit(['\\', '/']).next().unwrap_or(t);
                let name = name.rsplit_once('.').map(|n| n.0).unwrap_or(name);
                let (rect, _) = ui.allocate_exact_size(CARD, Sense::hover());
                let r = picture_card(ui, rect, Id::new(("easy paint", i)), ed.paint_layer == i, name, |ui, img| match shelf.swatches.get(&t.to_lowercase()) {
                    Some(h) => {
                        egui::Image::new((h.id(), img.size())).corner_radius(CornerRadius::same(5)).paint_at(ui, img);
                    }
                    None => shelf.wanted_swatches.push(t.clone()),
                });
                if r.clicked() {
                    ed.paint_layer = i;
                }
            }
            let (rect, _) = ui.allocate_exact_size(CARD, Sense::hover());
            if picture_card(ui, rect, Id::new("easy paint more"), false, tr("Another…"), |ui, img| icons::paint(ui.painter(), Icon::Add, img.center(), 30.0, pal().text_dim)).clicked() {
                st.texture_picker = Some(String::new());
                st.texture_pick_for = None;
            }
        });
    });
}

/// What the mouse does now, in one line at the top of the view; a message takes its place.
fn hint(ctx: &egui::Context, view: egui::Rect, st: &UiState, ed: &mut Editor) {
    ed.toasts.retain(|t| t.at.elapsed().as_secs_f32() < 6.0);
    let (text, color) = match ed.toasts.last() {
        Some(t) => (t.text.clone(), if t.error { pal().error } else { pal().text_strong }),
        None => (what_now(st, ed).to_string(), pal().text_dim),
    };
    if text.is_empty() {
        return;
    }
    egui::Area::new(Id::new("easy hint")).order(egui::Order::Middle).interactable(false).pivot(egui::Align2::CENTER_TOP).fixed_pos(egui::pos2(view.center().x, view.top() + 12.0)).show(ctx, |ui| {
        ui.set_max_width((view.width() - 140.0).clamp(120.0, 640.0));
        card_frame().inner_margin(Margin::symmetric(14, 7)).show(ui, |ui| ui.label(RichText::new(text).color(color)));
    });
}

fn what_now(st: &UiState, ed: &Editor) -> &'static str {
    if let Some(h) = ed.draw_hint() {
        return h;
    }
    let pick = ed.object_type.is_none();
    match st.easy.tab {
        Tab::Select if ed.selected.is_some() => "",
        Tab::Select => tr("Choose below what to build, or click something on the map to change it"),
        Tab::Roads if ed.road_type.is_none() => tr("Choose a road below"),
        Tab::Roads if ed.road_brush.on => tr("Click a road to change that piece, or drag along it for a stretch"),
        Tab::Roads if ed.street_grid.on => match ed.street_grid.corners.len() {
            0 => tr("Click the first corner of the blocks"),
            1 => tr("Click where their front street ends"),
            _ => tr("Click how deep they go: the streets and junctions are built"),
        },
        Tab::Roads if ed.roundabout => tr("Click the middle of the roundabout, then how big it is"),
        Tab::Roads if ed.bus_pocket => tr("Click the side of a road: the bay and its stop are built there"),
        Tab::Roads if ed.road_start_active() && st.easy.fingers => tr("Tap where it ends. Hold a finger on the map to stop"),
        Tab::Roads if ed.road_start_active() => tr("Click where it ends. Shift: straight. Right-click: stop"),
        Tab::Roads => tr("Click where the road starts"),
        Tab::Stops if !pick && ed.stop_far => tr("No road near enough here: a bus could not stop. Go nearer to one"),
        Tab::Buildings if pick => tr("Choose a building below"),
        Tab::Nature if pick => tr("Choose a tree below"),
        Tab::Stops if pick => tr("Choose what to place below"),
        Tab::Nature if ed.plant_brush => tr("Drag over the ground to plant the trees"),
        Tab::Stops if st.easy.chip() == 0 => tr("Click beside a road: the stop goes onto its footway, facing the traffic's way. Shift: put it freely"),
        Tab::Buildings | Tab::Nature | Tab::Stops => tr("Click where it goes: it turns to the road by itself. Hold the right button and drag to turn it"),
        Tab::Ground if ed.terrain_mode == TerrainMode::Ramp => tr("Click where the slope starts, then where it ends"),
        Tab::Ground => tr("Drag over the ground to shape it"),
        Tab::Water if ed.water_shape == WaterShape::Lake => tr("Click the shore round, and the first point again to fill it"),
        Tab::Water if ed.water_shape == WaterShape::River => tr("Click along the river, and the last point again to dig it"),
        Tab::Water if ed.water_shape == WaterShape::Remove => tr("Click the water that is to go"),
        Tab::Water => tr("Drag over the ground to dig the water's bed"),
        Tab::Paint => tr("Drag over the ground to paint it"),
        Tab::Land => tr("Click an empty square beside the map. Shift + right-click takes a square away"),
        Tab::Bulldozer => tr("Click what is to go. A road goes up to the next junction"),
    }
}

/// The commands whose keys the Easy mode answers: those with something to show for it there.
pub(crate) fn answers(c: crate::controls::Cmd) -> bool {
    use crate::controls::Cmd::*;
    matches!(c, Forward | Back | Left | Right | TurnLeft | TurnRight | Undo | Redo | Save | Copy | Cut | Paste | Duplicate | SelectAll | Find | Commands | Settings | Rotate | BuildRoad | Confirm | TileGrid | LookDown | View2d | BrushSmaller | BrushLarger | Delete | Focus | TestDrive | Picture)
}

/// At the view's top right: which way north is, the plan view, and how the view is moved.
fn view_buttons(ctx: &egui::Context, view: egui::Rect, st: &mut UiState, prefs: &Prefs, status: &Status, actions: &mut Vec<Action>) {
    let p = pal();
    let yaw = status.cam.map(|c| c.yaw).unwrap_or(0.0).to_radians() as f32;
    egui::Area::new(Id::new("easy view")).order(egui::Order::Middle).pivot(egui::Align2::RIGHT_TOP).fixed_pos(view.right_top() + Vec2::new(-12.0, 12.0)).show(ctx, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.vertical(|ui| {
            let round = |ui: &mut egui::Ui, on: bool, name: &str, tip: String| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
                ui.painter().circle(rect.center(), 17.0, if resp.hovered() { p.widget_hover } else { p.window }, Stroke::new(1.5, if on { p.accent } else { p.border }));
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
                (rect.center(), resp.on_hover_text(tip))
            };
            if !st.view_2d {
                let (c, r) = round(ui, false, tr("Turn the view to north"), tr("Turn the view to north").into());
                // (the needle: its bright half points north)
                let way = Vec2::new(-yaw.sin(), -yaw.cos());
                let side = Vec2::new(-way.y, way.x) * 4.0;
                let paint = ui.painter();
                paint.add(egui::Shape::convex_polygon(vec![c + way * 12.0, c + side, c - side], p.accent, Stroke::NONE));
                paint.add(egui::Shape::convex_polygon(vec![c - way * 12.0, c - side, c + side], p.text_dim, Stroke::NONE));
                if r.clicked() {
                    actions.push(Action::ViewStep(0.0, 0.0, true));
                }
            }
            let key = crate::controls::key_hint(crate::controls::Cmd::View2d);
            let tip = if st.view_2d { tr("Back to the 3D view") } else { tr("The plan view from above, north up") };
            let (c, r) = round(ui, st.view_2d, tip, format!("{tip}{key}"));
            ui.painter().text(c, egui::Align2::CENTER_CENTER, if st.view_2d { "3D" } else { "2D" }, egui::FontId::proportional(13.0), p.text_strong);
            if r.clicked() {
                st.view_2d = !st.view_2d;
            }
            // (fingers pinch and twist, and have no such mouse)
            if st.easy.fingers {
                return;
            }
            for (icon, name, turn, near) in [(Icon::Add, tr("Nearer"), 0.0, 1.0), (Icon::Flatten, tr("Farther"), 0.0, -1.0)] {
                let (c, r) = round(ui, false, name, name.into());
                icons::paint(ui.painter(), icon, c, 19.0, p.text);
                if r.clicked() {
                    actions.push(Action::ViewStep(turn, near, false));
                }
            }
            if !prefs.omsi_controls {
                let (c, r) = round(ui, false, tr("Moving the view"), tr("Moving the view").into());
                ui.painter().text(c, egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(16.0), p.text_strong);
                egui::Popup::menu(&r).align(egui::RectAlign::LEFT_START).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| controls_card(ui, prefs, actions));
            }
        });
    });
}

fn controls_card(ui: &mut egui::Ui, prefs: &Prefs, actions: &mut Vec<Action>) {
    ui.set_max_width(330.0);
    ui.label(RichText::new(tr("Moving the view")).strong().color(pal().text_strong));
    egui::Grid::new("easy controls").num_columns(2).spacing([14.0, 5.0]).show(ui, |ui| {
        for (what, how) in [
            (trc("verb: move the map", "Move"), tr("W A S D, the arrows, or drag with the right button")),
            (trc("verb: rotate", "Turn"), tr("Drag with the middle button (or Alt and the left one), Q and E")),
            (tr("Tilt"), tr("Middle button up and down, Page Up and Page Down")),
            (tr("Nearer, farther"), tr("The wheel, + and −")),
            (tr("Faster"), tr("Hold Shift")),
            (tr("Turn a building"), tr("Right button held and dragged, before it is put down")),
            (tr("Put the tool away"), tr("Right-click, or Esc")),
        ] {
            ui.label(RichText::new(what).color(pal().text_strong));
            ui.add(egui::Label::new(RichText::new(how).color(pal().text_dim)).wrap());
            ui.end_row();
        }
    });
    let mut on = prefs.edge_scroll;
    if crate::theme::tick(ui, &mut on, tr("Move the view with the pointer at the window's edge")).clicked() {
        actions.push(Action::SetEdgeScroll(on));
    }
}

/// The thing selected: what it is, and the few things one does with it.
fn selection_card(ctx: &egui::Context, view: egui::Rect, st: &mut UiState, ed: &mut Editor, shelf: &mut Shelf, actions: &mut Vec<Action>) {
    let Some(sel) = ed.selected.filter(|_| st.easy.tab == Tab::Select) else { return };
    let file = ed.doc.as_ref().and_then(|d| match sel {
        Sel::Object(k, id) => crate::selection::any_object(d, k, id).map(|o| o.file.clone()),
        Sel::Spline(k, id) => d.spline(k, id).map(|s| s.file.clone()),
        Sel::Attached(k, id) => d.attachment(k, id).map(|a| a.file.clone()),
    });
    let Some(file) = file else { return };
    let many = ed.selection().len();
    let road = matches!(sel, Sel::Spline(..));
    egui::Area::new(Id::new("easy selection")).order(egui::Order::Middle).pivot(egui::Align2::RIGHT_CENTER).fixed_pos(egui::pos2(view.right() - 12.0, view.center().y)).show(ctx, |ui| {
        card_frame().show(ui, |ui| {
            ui.set_width(190.0);
            let (img, _) = ui.allocate_exact_size(Vec2::new(190.0, 110.0), Sense::hover());
            ui.painter().rect_filled(img, CornerRadius::same(8), pal().field);
            match shelf.thumbs.get(&file.to_lowercase()) {
                Some(Some(t)) => {
                    egui::Image::new((t.id, Vec2::splat(104.0))).paint_at(ui, egui::Rect::from_center_size(img.center(), Vec2::splat(104.0)));
                }
                Some(None) => {}
                None => shelf.wanted.push((file.clone(), road)),
            }
            let name = shelf.lib.find(&file).map(|a| a.name.clone()).unwrap_or_else(|| file.rsplit('\\').next().unwrap_or(&file).to_string());
            super::long_label(ui, &name, egui::TextStyle::Body, pal().text_strong);
            if many > 1 {
                ui.label(RichText::new(format!("{} {many}", tr("Selected:"))).small().color(pal().text_dim));
            }
            if let (Sel::Object(k, id), 1) = (sel, many) {
                stop_name(ui, ed, k, id);
            }
            let wide = Vec2::new(190.0, 32.0);
            if !road {
                ui.label(RichText::new(tr("Drag it to move it")).small().color(pal().text_dim));
                let now = ed.xform;
                let turn = now == crate::editor::Xform::Rotate;
                if ui.add(egui::Button::new(icons::labelled(Icon::Rotate, trc("verb: rotate", "Turn"))).selected(turn).min_size(wide)).clicked() {
                    ed.xform = if turn { crate::editor::Xform::Select } else { crate::editor::Xform::Rotate };
                }
                if ui.add(egui::Button::new(icons::labelled(Icon::Copy, tr("Duplicate"))).min_size(wide)).clicked() {
                    actions.push(Action::Duplicate);
                }
                crate::ui_construct::object_section(ui, ed, actions);
            } else if let Sel::Spline(k, id) = sel {
                if ui.add(egui::Button::new(icons::labelled(Icon::Road, trc("subject of a sentence", "The whole road"))).min_size(wide)).clicked() {
                    ed.select_chain(k, id);
                }
                crate::ui_edit::viaduct_buttons(ui, crate::ui_edit::viaduct_selected(ed), actions);
            }
            super::place_options::button(ui, ed, true);
            if ui.add(egui::Button::new(icons::labelled(Icon::Tune, tr("All its settings"))).min_size(wide)).on_hover_text(tr("Goes to the Advanced mode with it selected")).clicked() {
                actions.push(Action::SetEasy(false));
            }
            if ui.add(egui::Button::new(icons::labelled(Icon::Delete, tr("Delete"))).min_size(wide)).clicked() {
                ed.delete_selected();
            }
        });
    });
}

/// A bus stop's name, and what is wrong with the stop: a name another one far off has, no road
/// near.
fn stop_name(ui: &mut egui::Ui, ed: &mut Editor, k: crate::doc::TileKey, id: i64) {
    let Some(doc) = ed.doc.as_ref() else { return };
    let Some(o) = doc.object(k, id).filter(|o| o.flag == 7 && o.extra.len() >= 4) else { return };
    let at = crate::doc::tile_origin(k) + glam::DVec2::new(o.pos[0], o.pos[1]);
    let mut name = o.extra[0].clone();
    let stops = crate::stops::all(doc);
    ui.label(RichText::new(tr("Stop name")).small().color(pal().text_dim));
    let mut new = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY)).changed().then(|| (name.clone(), true));
    match crate::ui_stops::pair(ui, &stops, id, ed.stop_far) {
        Some(crate::ui_stops::PairAction::Split) => new = Some((crate::stops::unique_name(&stops, Some(id), &format!("{} 2", name.trim()), at), false)),
        Some(crate::ui_stops::PairAction::MakeUnique) => new = Some((crate::stops::unique_name(&stops, Some(id), &name, at), true)),
        None => {}
    }
    match new {
        Some((name, pair)) => {
            ed.begin_panel_step(tr("Edit object"));
            if let Some(doc) = ed.doc.as_mut() {
                crate::stops::rename(doc, &mut ed.history, k, id, &name, pair);
            }
        }
        None => ed.end_panel_step_if_idle(ui.ctx()),
    }
}

/// The Easy mode's whole screen; gives back the view's rectangle and whether the mouse is on it.
pub(super) fn screen(root: &mut egui::Ui, st: &mut UiState, ed: &mut Editor, f: super::quick_bar::BarFacts, prefs: &Prefs, status: &Status, mut shelf: Shelf, actions: &mut Vec<Action>) -> (egui::Rect, bool) {
    top_bar(root, st, ed, f, prefs, actions);
    // (a tool taken up with its key, or let go of with Esc)
    if Tab::of(ed).is_some_and(|t| t.tool() != st.easy.tab.tool() || (t == Tab::Bulldozer) != (st.easy.tab == Tab::Bulldozer)) {
        st.easy.tab = Tab::of(ed).unwrap_or_default();
        st.easy.take_up(ed);
    }
    let mut view = (egui::Rect::NOTHING, false);
    egui::CentralPanel::default().frame(Frame::NONE).show(root, |ui| {
        let rect = ui.max_rect();
        let resp = ui.interact(rect, Id::new("viewport"), Sense::hover());
        view = (rect, resp.contains_pointer());
    });
    let ctx = root.ctx().clone();
    if view.0.is_positive() {
        let above = dock(&ctx, view.0, st, ed);
        st.easy.tray_top = Some(tray(&ctx, view.0, above, st, ed, &mut shelf, actions).unwrap_or(above));
        hint(&ctx, view.0, st, ed);
        view_buttons(&ctx, view.0, st, prefs, status, actions);
        selection_card(&ctx, view.0, st, ed, &mut shelf, actions);
        if status.loading > 0 || shelf.lib.scanning {
            egui::Area::new(Id::new("easy loading")).order(egui::Order::Middle).interactable(false).fixed_pos(view.0.left_top() + Vec2::splat(12.0)).show(&ctx, |ui| {
                card_frame().inner_margin(Margin::symmetric(10, 6)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(tr("loading")).small().color(pal().text_dim));
                    });
                });
            });
        }
    }
    view
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str, category: Category) -> crate::library::Asset {
        crate::library::Asset {
            kind: Kind::Object,
            rel: format!("Sceneryobjects\\{name}.sco"),
            name: name.into(),
            dir: String::new(),
            category,
            haystack: crate::i18n::plain(name),
            from_content: false,
            is_bus_stop: false,
            is_entry_point: false,
            is_car_park: false,
            abs_height: false,
            lamp: false,
            light_head: false,
            light_program: false,
            helpers: Vec::new(),
            paths: 0,
            half_width: 0.0,
            lanes: (0, 0, 0),
            spline_paths: Vec::new(),
        }
    }

    #[test]
    fn the_keys_follow_the_bar_and_leave_the_advanced_tools_alone() {
        use winit::keyboard::KeyCode::{Digit0, Digit1, Digit2, Digit9, KeyB, KeyR};
        assert_eq!([Digit1, Digit2, Digit9, Digit0, KeyB, KeyR].map(Tab::of_key), [Some(Tab::Select), Some(Tab::Roads), Some(Tab::Land), Some(Tab::Bulldozer), Some(Tab::Bulldozer), None]);
        use crate::controls::Cmd;
        assert!(answers(Cmd::Undo) && answers(Cmd::Rotate));
        assert!(!answers(Cmd::EditMesh) && !answers(Cmd::HideSelected) && !answers(Cmd::ToolTraffic));
    }

    #[test]
    fn only_what_is_half_drawn_is_taken_back() {
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(1));
        let mut e = Easy::default();
        e.go(Tab::Roads, &mut ed);
        assert!(!ed.half_done() && !ed.in_hand());
        ed.street_grid.corners.push(Default::default());
        assert!(ed.half_done());
        e.picked.insert(Tab::Buildings, "house".into());
        e.picked.insert(Tab::Nature, "oak".into());
        e.go(Tab::Buildings, &mut ed);
        assert!(ed.in_hand() && !ed.half_done(), "a house can be turned");
        e.go(Tab::Nature, &mut ed);
        assert!(!ed.in_hand(), "a brush of trees cannot");
    }

    #[test]
    fn every_tab_takes_up_its_tool_and_is_found_again_from_it() {
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(1));
        let mut e = Easy::default();
        for t in Tab::ALL {
            e.go(t, &mut ed);
            assert_eq!(ed.tool, t.tool(), "{t:?}");
            assert_eq!(ed.bulldozer, t == Tab::Bulldozer);
            let back = Tab::of(&ed).unwrap();
            // (trees are objects too: the tool alone cannot tell them from buildings)
            assert!(back == t || (t == Tab::Nature && back == Tab::Buildings), "{t:?} came back as {back:?}");
        }
    }

    #[test]
    fn each_tab_keeps_what_was_chosen_in_it() {
        let mut ed = Editor::default();
        ed.open(crate::selection::tests::flat_map(1));
        let mut e = Easy::default();
        e.picked.insert(Tab::Buildings, "house".into());
        e.picked.insert(Tab::Nature, "oak".into());
        e.go(Tab::Nature, &mut ed);
        assert_eq!((ed.object_type.as_deref(), ed.plant_brush), (Some("oak"), true));
        e.go(Tab::Buildings, &mut ed);
        assert_eq!((ed.object_type.as_deref(), ed.plant_brush), (Some("house"), false), "a house is not sprayed");
    }

    #[test]
    fn lamps_are_no_buildings_and_nothing_is_lost_from_everything() {
        let mut lib = Library::default();
        lib.assets = vec![asset("Wohnhaus 3", Category::Objects), asset("Street lamp", Category::Objects), asset("Rock", Category::Objects), asset("Oak", Category::Trees)];
        let mut e = Easy { tab: Tab::Buildings, ..Default::default() };
        e.list(&lib, &[], &[], None);
        assert_eq!(e.list, [0]);
        e.chip.insert(Tab::Buildings, 1);
        e.list(&lib, &[], &[], None);
        assert_eq!(e.list, [1]);
        e.chip.insert(Tab::Buildings, 2);
        e.list(&lib, &[], &[], None);
        assert_eq!(e.list, [0, 1, 2]);
        // (a starred one comes first)
        e.list(&lib, &[lib.assets[2].rel.clone()], &[], None);
        assert_eq!(e.list, [2, 0, 1]);
        e.search = "lamp".into();
        e.list(&lib, &[], &[], None);
        assert_eq!(e.list, [1]);
    }

    #[test]
    fn the_bus_stops_open_with_the_usual_stop_in_hand() {
        let mut lib = Library::default();
        lib.assets = ["a", "Generic\\bus_stop", "z"].map(|n| crate::library::Asset { is_bus_stop: true, ..asset(n, Category::Stops) }).to_vec();
        let rel = |i: usize| Some(lib.assets[i].rel.clone());
        let mut doc = crate::selection::tests::flat_map(1);
        let mut e = Easy { tab: Tab::Stops, at_start: true, ..Default::default() };
        e.list(&lib, &[], &[], Some(&doc));
        assert_eq!(e.usual_stop(&lib), rel(1), "the game's own on a map without stops");
        let t = doc.tiles.values_mut().next().unwrap();
        t.tile.objects.push(omsi_map::MapObject { file: lib.assets[2].rel.clone(), ..Default::default() });
        t.touch_content();
        e.ordered = None;
        e.list(&lib, &[], &[], Some(&doc));
        assert_eq!(e.usual_stop(&lib), rel(2), "the one the map uses");
        // (a start point chosen under the same tab is no stop)
        e.picked.insert(Tab::Stops, "entry.sco".into());
        assert_eq!(e.usual_stop(&lib), rel(2));
        e.picked.insert(Tab::Stops, lib.assets[0].rel.clone());
        assert_eq!(e.usual_stop(&lib), rel(0), "the one chosen last");
    }

    #[test]
    fn a_one_way_road_is_known_by_its_lanes() {
        let mut a = asset("road", Category::Roads);
        for (ways, one) in [(vec![(0, 0), (0, 0), (1, 2)], true), (vec![(0, 0), (0, 1)], false), (vec![(0, 2)], false), (vec![(1, 0)], false)] {
            a.spline_paths = ways;
            assert_eq!(one_way(&a), one);
        }
    }

    #[test]
    fn what_the_map_is_made_of_comes_first() {
        let mut lib = Library::default();
        lib.assets = ["a", "b", "c", "d"].map(|n| asset(n, Category::Roads)).to_vec();
        for a in &mut lib.assets {
            a.kind = crate::library::Kind::Spline;
            a.spline_paths = vec![(0, 0), (0, 1)];
        }
        let rel = |i: usize| lib.assets[i].rel.clone();
        let mut doc = crate::selection::tests::flat_map(1);
        let mut e = Easy { tab: Tab::Roads, at_start: true, ..Default::default() };
        e.list(&lib, &[], &[], Some(&doc));
        assert_eq!((e.list.clone(), e.on_map), (vec![0, 1, 2, 3], 0));
        let t = doc.tiles.values_mut().next().unwrap();
        for (n, i) in [(1, 1), (2, 3)] {
            for _ in 0..n {
                t.tile.splines.push(omsi_map::MapSpline { file: rel(i).to_uppercase(), ..Default::default() });
            }
        }
        t.touch_content();
        // (looked at again: the most used first, then the one taken up lately, then the rest)
        e.ordered = None;
        e.list(&lib, &[], &[rel(2)], Some(&doc));
        assert_eq!((e.list.clone(), e.on_map), (vec![3, 1, 2, 0], 2));
        // (scrolled along the tray, its order stays under the hand)
        e.at_start = false;
        doc.tiles.values_mut().next().unwrap().tile.splines.clear();
        doc.tiles.values_mut().next().unwrap().touch_content();
        e.list(&lib, &[], &[], Some(&doc));
        assert_eq!(e.on_map, 2);
    }
}
