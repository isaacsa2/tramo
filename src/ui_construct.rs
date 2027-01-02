//! The Build mode's window: shelters, stops and station buildings put together on a grid with
//! the mouse. The floor is dragged out, walls are pulled along the grid, doors, windows and
//! columns go where the pointer is, and the roof follows by itself (`crate::construct`). It is
//! saved as an ordinary object and opens here again.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use egui::{Align2, Color32, FontId, Key, Modifiers, PointerButton, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use glam::{Vec2 as V2, Vec3};
use tramo_mesh::{Material, TriMesh};

use crate::construct::{self, Cell, Edge, Finish, Opening, Plan, RoofKind, Wall, LIMIT};
use crate::editable;
use crate::editor::Editor;
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::import3d::preview::{picture, View};
use crate::install::Roots;
use crate::theme::pal;
use crate::ui::Action;

/// What the window, or a button elsewhere, asks the app for.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// The window opened, or closed.
    Toggle,
    /// The object of this file opened to go on building it.
    Edit(String),
    /// Written over the object it came from, or as a new one.
    Save { new: bool },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tool {
    #[default]
    Floor,
    Wall,
    Door,
    Window,
    Column,
    Paint,
    Erase,
}

impl Tool {
    const ALL: [Tool; 7] = [Tool::Floor, Tool::Wall, Tool::Door, Tool::Window, Tool::Column, Tool::Paint, Tool::Erase];

    fn icon(self) -> Icon {
        match self {
            Tool::Floor => Icon::Tiles,
            Tool::Wall => Icon::Line,
            Tool::Door => Icon::Login,
            Tool::Window => Icon::Grid,
            Tool::Column => Icon::SideView,
            Tool::Paint => Icon::Paint,
            Tool::Erase => Icon::Eraser,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tool::Floor => tr("Floor"),
            Tool::Wall => tr("Wall"),
            Tool::Door => tr("Door"),
            Tool::Window => trc("in a wall", "Window"),
            Tool::Column => tr("Column"),
            Tool::Paint => tr("Paint"),
            Tool::Erase => tr("Erase"),
        }
    }

    /// What the next click does.
    fn hint(self) -> &'static str {
        match self {
            Tool::Floor => tr("Drag over the grid to lay the floor"),
            Tool::Wall => tr("Drag to pull a wall along the grid. Hold Shift for the four walls of a room"),
            Tool::Door => tr("Click a wall to put a door there. Click the door again to take it out"),
            Tool::Window => tr("Click a wall to put a window there. Click the window again to take it out"),
            Tool::Column => tr("Click where the grid's lines cross to put a column. Click it again to take it out"),
            Tool::Paint => tr("Choose a material, then click a wall or the floor. Hold Shift to paint one metre only"),
            Tool::Erase => tr("Click a thing to take it away, or drag over several"),
        }
    }
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hit {
    Column(Cell),
    Wall(Edge),
    Floor(Cell),
}

/// What is being built: a step of the window's own history.
#[derive(Clone, PartialEq)]
struct Project {
    plan: Plan,
    name: String,
    collision: bool,
    /// The object it was saved as, or opened from.
    rel: Option<String>,
}

impl Default for Project {
    fn default() -> Self {
        Project { plan: Plan::default(), name: String::new(), collision: true, rel: None }
    }
}

/// The plan as it is drawn.
struct Drawn {
    plan: Plan,
    parts: Vec<(String, TriMesh)>,
    materials: Vec<Material>,
    textures: Vec<Option<Arc<image::RgbaImage>>>,
    /// Which drawing this is (a picture of another one is out of date).
    rev: u64,
}

/// What a picture was drawn of: the drawing, with its roof or without, the camera, the size.
type Shot = (u64, bool, [u32; 6], (u32, u32));

pub struct Builder {
    pub open: bool,
    /// The pointer is over the window or one of its fields has the keyboard: the map does not
    /// take the keys.
    pub takes_keys: bool,
    now: Project,
    /// The project as the last step of the history left it.
    settled: Project,
    undo: Vec<Project>,
    redo: Vec<Project>,
    tool: Tool,
    wall: Finish,
    floor: Finish,
    /// Where on the floor's plane the button went down.
    from: Option<Vec3>,
    yaw: f32,
    pitch: f32,
    /// Points a metre.
    scale: f32,
    centre: Vec3,
    show_roof: bool,
    drawn: Option<Drawn>,
    shot: Option<(Shot, egui::TextureHandle)>,
    swatches: HashMap<Finish, egui::TextureHandle>,
    note: Option<&'static str>,
}

impl Default for Builder {
    fn default() -> Self {
        Builder {
            open: false,
            takes_keys: false,
            now: Project::default(),
            settled: Project::default(),
            undo: Vec::new(),
            redo: Vec::new(),
            tool: Tool::Floor,
            wall: Finish::Plaster,
            floor: Finish::Paving,
            from: None,
            yaw: 0.5,
            pitch: 0.75,
            scale: 55.0,
            centre: Vec3::new(0.0, 0.0, 1.0),
            show_roof: false,
            drawn: None,
            shot: None,
            swatches: HashMap::new(),
            note: None,
        }
    }
}

/// How many steps back the history keeps.
const HISTORY: usize = 200;

fn cell_of(p: Vec3) -> Cell {
    let c = |v: f32| (v.floor() as i32).clamp(-LIMIT, LIMIT - 1);
    (c(p.x), c(p.y))
}

fn crossing_of(p: Vec3) -> Cell {
    let c = |v: f32| (v.round() as i32).clamp(-LIMIT, LIMIT);
    (c(p.x), c(p.y))
}

/// The cells of the rectangle between two.
fn cells_between(a: Cell, b: Cell) -> Vec<Cell> {
    (a.1.min(b.1)..=a.1.max(b.1)).flat_map(|y| (a.0.min(b.0)..=a.0.max(b.0)).map(move |x| (x, y))).collect()
}

/// The metre of the grid's lines nearest a place on the floor, and how far off it is.
fn edge_near(p: Vec3) -> (Edge, f32) {
    let (x, y) = cell_of(p);
    let (fx, fy) = (p.x - x as f32, p.y - y as f32);
    let e = |x, y, north| Edge { x, y, north };
    [(e(x, y, false), fy), (e(x, y + 1, false), 1.0 - fy), (e(x, y, true), fx), (e(x + 1, y, true), 1.0 - fx)].into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((e(x, y, false), fy))
}

/// How far a point is from the line between two.
fn off(p: V2, a: V2, b: V2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// A metre of wall standing up between two heights.
fn upright(e: Edge, z0: f32, z1: f32) -> [Vec3; 4] {
    let [a, b] = e.ends().map(|(x, y)| V2::new(x as f32, y as f32));
    [a.extend(z0), b.extend(z0), b.extend(z1), a.extend(z1)]
}

impl Builder {
    /// Open the construction an object was saved from; whether it is one.
    pub fn edit(&mut self, roots: &Roots, rel: &str) -> bool {
        let Some(src) = editable::load(roots, rel) else { return false };
        let Some(plan) = src.build else { return false };
        let plan = plan.held();
        // (its mesh may have been worked on by hand since)
        self.note = (!plan.made(&src.model)).then(|| tr("This object's mesh or materials were changed by hand. Saving it here makes them anew."));
        self.start(Project { plan, name: src.name, collision: src.collision, rel: Some(rel.to_string()) });
        self.open = true;
        true
    }

    /// Another project, the one before it an undo away.
    fn start(&mut self, p: Project) {
        self.show_roof = !p.plan.is_empty();
        self.now = p;
        self.from = None;
        self.centre = Vec3::new(0.0, 0.0, 1.0);
    }

    /// Write it; the object's file, and whether it is a new one to be put on the map.
    pub fn save(&mut self, roots: &Roots, new: bool) -> anyhow::Result<(String, bool)> {
        let over = self.now.rel.clone().filter(|_| !new);
        // (an object on maps already keeps its origin: its copies would move)
        let plan = if over.is_some() { self.now.plan.clone() } else { self.now.plan.centred() };
        let rel = construct::save(roots, over.as_deref(), &self.now.name, &plan, self.now.collision)?;
        let made = over.is_none();
        self.note = None;
        if made {
            self.now.plan = plan;
            self.now.rel = Some(rel.clone());
            // (no step back to before the object was: saved from there it would be made twice)
            self.settled = self.now.clone();
            self.undo.clear();
            self.redo.clear();
        }
        Ok((rel, made))
    }

    /// Close the step of the history once nothing is held.
    fn settle(&mut self, ctx: &egui::Context) {
        if self.now == self.settled || ctx.input(|i| i.pointer.any_down()) || ctx.egui_wants_keyboard_input() {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.settled, self.now.clone()));
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn step_back(&mut self) {
        if let Some(p) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.now, p.clone()));
            self.settled = p;
            self.from = None;
        }
    }

    fn step_on(&mut self) {
        if let Some(p) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.now, p.clone()));
            self.settled = p;
            self.from = None;
        }
    }

    /// What the tool does between two places on the floor (the same one for a click).
    fn act(&mut self, a: Vec3, b: Vec3, hit: Option<Hit>, shift: bool) {
        let click = cell_of(a) == cell_of(b);
        let plan = &mut self.now.plan;
        match self.tool {
            Tool::Floor => plan.floor.extend(cells_between(cell_of(a), cell_of(b)).into_iter().map(|c| (c, self.floor))),
            Tool::Wall => {
                for e in Edge::between(crossing_of(a), crossing_of(b), shift) {
                    let opening = plan.walls.get(&e).and_then(|w| w.opening);
                    plan.walls.insert(e, Wall { look: self.wall, opening });
                }
            }
            Tool::Door | Tool::Window => {
                let o = Some(if self.tool == Tool::Door { Opening::Door } else { Opening::Window });
                if let Some(Hit::Wall(e)) = hit
                    && let Some(w) = plan.walls.get_mut(&e)
                {
                    w.opening = if w.opening == o { None } else { o };
                }
            }
            Tool::Column => {
                let c = crossing_of(b);
                if !plan.columns.remove(&c) {
                    plan.columns.insert(c);
                }
            }
            Tool::Paint => match hit {
                Some(Hit::Wall(e)) => {
                    for e in if shift { vec![e] } else { plan.walls_like(e) } {
                        if let Some(w) = plan.walls.get_mut(&e) {
                            w.look = self.wall;
                        }
                    }
                }
                Some(Hit::Floor(c)) => {
                    let cells = if shift { vec![c] } else { plan.floor_like(c) };
                    plan.floor.extend(cells.into_iter().map(|c| (c, self.floor)));
                }
                _ => {}
            },
            Tool::Erase if click => match hit {
                Some(Hit::Column(c)) => {
                    plan.columns.remove(&c);
                }
                Some(Hit::Wall(e)) => {
                    // (a door or window goes before the wall it is in)
                    match plan.walls.get_mut(&e) {
                        Some(w) if w.opening.is_some() => w.opening = None,
                        _ => {
                            plan.walls.remove(&e);
                        }
                    }
                }
                Some(Hit::Floor(c)) => {
                    plan.floor.remove(&c);
                }
                None => {}
            },
            Tool::Erase => {
                let cells: BTreeSet<Cell> = cells_between(cell_of(a), cell_of(b)).into_iter().collect();
                plan.floor.retain(|c, _| !cells.contains(c));
                plan.walls.retain(|e, _| !e.cells().iter().any(|c| cells.contains(c)));
                plan.columns.retain(|&(x, y)| ![(x, y), (x - 1, y), (x, y - 1), (x - 1, y - 1)].iter().any(|c| cells.contains(c)));
            }
        }
    }

    /// What is seen at a pixel of the view: a column, the nearest wall, the floor.
    fn hit(&self, view: &View, at: V2) -> Option<Hit> {
        let plan = &self.now.plan;
        let (z0, z1) = (plan.floor_height, plan.floor_height + plan.wall_height);
        let (o, f) = (view.at_pixel(at.x, at.y), view.forward);
        let metre = view.project(view.right).distance(view.project(Vec3::ZERO));
        let column = plan.columns.iter().find(|&&(x, y)| {
            let p = |z: f32| view.project(Vec3::new(x as f32, y as f32, z)).truncate();
            off(at, p(z0), p(z1)) < 0.15 * metre
        });
        if let Some(c) = column {
            return Some(Hit::Column(*c));
        }
        let through = |e: &Edge| -> Option<f32> {
            let (gap, way) = if e.north { (e.x as f32 - o.x, f.x) } else { (e.y as f32 - o.y, f.y) };
            if way.abs() < 1e-3 {
                return None;
            }
            let t = gap / way;
            let q = o + f * t;
            let along = if e.north { q.y - e.y as f32 } else { q.x - e.x as f32 };
            ((0.0..=1.0).contains(&along) && (z0..=z1).contains(&q.z)).then_some(t)
        };
        let wall = plan.walls.keys().filter_map(|e| Some((through(e)?, *e))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, e)) = wall {
            return Some(Hit::Wall(e));
        }
        let p = on_floor(view, at, z0);
        // (from straight above a wall is a line: near it will do)
        let (e, d) = edge_near(p);
        if self.pitch > 1.3 && d < 0.3 && plan.walls.contains_key(&e) {
            return Some(Hit::Wall(e));
        }
        let c = cell_of(p);
        plan.floor.contains_key(&c).then_some(Hit::Floor(c))
    }

    /// What the next click or the drag would touch, to be marked in the view.
    fn marks(&self, a: Vec3, b: Vec3, hit: Option<Hit>, shift: bool) -> Vec<[Vec3; 4]> {
        let plan = &self.now.plan;
        let (z, top) = (plan.floor_height, plan.floor_height + plan.wall_height);
        let sheet = |a: Cell, b: Cell| {
            let (x0, x1, y0, y1) = (a.0.min(b.0) as f32, a.0.max(b.0) as f32 + 1.0, a.1.min(b.1) as f32, a.1.max(b.1) as f32 + 1.0);
            [Vec3::new(x0, y0, z), Vec3::new(x1, y0, z), Vec3::new(x1, y1, z), Vec3::new(x0, y1, z)]
        };
        let post = |c: Cell| {
            let (x, y) = (c.0 as f32, c.1 as f32);
            [Vec3::new(x - 0.1, y, z), Vec3::new(x + 0.1, y, z), Vec3::new(x + 0.1, y, top), Vec3::new(x - 0.1, y, top)]
        };
        let thing = |h: Hit| match h {
            Hit::Column(c) => post(c),
            Hit::Wall(e) => upright(e, z, top),
            Hit::Floor(c) => sheet(c, c),
        };
        match (self.tool, hit) {
            (Tool::Floor, _) => vec![sheet(cell_of(a), cell_of(b))],
            (Tool::Wall, _) => {
                let (a, b) = (crossing_of(a), crossing_of(b));
                if a == b { vec![post(a)] } else { Edge::between(a, b, shift).into_iter().map(|e| upright(e, z, top)).collect() }
            }
            (Tool::Column, _) => vec![post(crossing_of(b))],
            (Tool::Door, Some(Hit::Wall(e))) => vec![upright(e, z, z + 2.1)],
            (Tool::Window, Some(Hit::Wall(e))) => vec![upright(e, z + 0.9, z + 2.1)],
            (Tool::Paint, Some(Hit::Wall(e))) if !shift => plan.walls_like(e).into_iter().map(|e| upright(e, z, top)).collect(),
            (Tool::Paint, Some(Hit::Floor(c))) if !shift => plan.floor_like(c).into_iter().map(|c| sheet(c, c)).collect(),
            (Tool::Paint, Some(h @ (Hit::Wall(_) | Hit::Floor(_)))) => vec![thing(h)],
            (Tool::Erase, _) if cell_of(a) != cell_of(b) => vec![sheet(cell_of(a), cell_of(b))],
            (Tool::Erase, Some(h)) => vec![thing(h)],
            _ => Vec::new(),
        }
    }

    /// The plan's meshes, made again when it changed.
    fn draw(&mut self) {
        if self.drawn.as_ref().is_some_and(|d| d.plan == self.now.plan) {
            return;
        }
        let before = self.drawn.take();
        let rev = before.as_ref().map_or(0, |d| d.rev + 1);
        let model = self.now.plan.model();
        // (each picture is drawn once)
        let known: HashMap<String, Arc<image::RgbaImage>> = before.into_iter().flat_map(|d| d.materials.into_iter().zip(d.textures)).filter_map(|(m, t)| Some((m.texture?, t?))).collect();
        let textures = model
            .materials
            .iter()
            .map(|m| {
                let file = m.texture.as_deref()?;
                known.get(file).cloned().or_else(|| Finish::ALL.into_iter().find(|f| f.file() == file).map(|f| Arc::new(f.picture())))
            })
            .collect();
        let parts = model.parts.iter().map(|p| (p.name.clone(), p.mesh.triangles(0.0))).collect();
        self.drawn = Some(Drawn { plan: self.now.plan.clone(), parts, materials: model.materials, textures, rev });
    }

    /// The building on its grid, turned, built on and drawn.
    fn view(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 4.0, pal().view);
        let (alt, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
        let d = resp.drag_delta();
        if resp.dragged_by(PointerButton::Secondary) || (alt && resp.dragged_by(PointerButton::Primary)) {
            self.yaw -= d.x * 0.01;
            self.pitch = (self.pitch + d.y * 0.01).clamp(0.15, 1.55);
        }
        if resp.hovered() {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            self.scale = (self.scale * (scroll * 0.002).exp() * zoom).clamp(8.0, 400.0);
        }
        let ppp = ui.ctx().pixels_per_point();
        let px = ((rect.width() * ppp) as u32, (rect.height() * ppp) as u32);
        let camera = |s: &Self| View::new(s.yaw, s.pitch, s.centre, s.scale * ppp, px);
        if resp.dragged_by(PointerButton::Middle) {
            let v = camera(self);
            self.centre += (v.up * d.y - v.right * d.x) / self.scale;
        }
        let view = camera(self);
        let to_ui = |w: Vec3| -> Pos2 {
            let q = view.project(w);
            rect.min + Vec2::new(q.x, q.y) / ppp
        };
        // the grid, its front marked
        let reach = LIMIT as f32;
        for k in -LIMIT..=LIMIT {
            let k = k as f32;
            let line = Stroke::new(1.0, pal().grid_major);
            p.line_segment([to_ui(Vec3::new(k, -reach, 0.0)), to_ui(Vec3::new(k, reach, 0.0))], line);
            p.line_segment([to_ui(Vec3::new(-reach, k, 0.0)), to_ui(Vec3::new(reach, k, 0.0))], line);
        }
        let south = self.now.plan.floor.keys().map(|c| c.1).min().unwrap_or(0) as f32;
        let (foot, tip) = (to_ui(Vec3::new(0.0, south - 0.3, 0.0)), to_ui(Vec3::new(0.0, south - 1.3, 0.0)));
        p.arrow(foot, tip - foot, Stroke::new(2.0, pal().accent));
        p.text(tip, Align2::CENTER_TOP, tr("front"), FontId::proportional(12.0), pal().accent);

        // what the pointer is at, and the tool used there
        let at_pixel = |q: Pos2| V2::new(q.x - rect.min.x, q.y - rect.min.y) * ppp;
        let z = self.now.plan.floor_height;
        let pointer = resp.interact_pointer_pos().or(resp.hover_pos());
        let (pressed, released, pinch) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.multi_touch().is_some()));
        let mut marks = Vec::new();
        if let Some(q) = pointer.filter(|_| !alt) {
            let here = on_floor(&view, at_pixel(q), z);
            let hit = self.hit(&view, at_pixel(q));
            if pressed && resp.contains_pointer() {
                self.from = Some(here);
            }
            marks = self.marks(self.from.unwrap_or(here), here, hit, shift);
            if let Some(a) = self.from.filter(|_| released) {
                self.act(a, here, hit, shift);
                marks.clear();
            }
            if let Some(a) = self.from.filter(|_| matches!(self.tool, Tool::Floor | Tool::Wall)) {
                let (a, b, more) = if self.tool == Tool::Floor { (cell_of(a), cell_of(here), 1) } else { (crossing_of(a), crossing_of(here), 0) };
                let (w, h) = ((a.0 - b.0).abs() + more, (a.1 - b.1).abs() + more);
                let text = if self.tool == Tool::Wall && !shift { format!("{} m", w.max(h)) } else { format!("{w} × {h} m") };
                p.text(q + Vec2::new(14.0, -14.0), Align2::LEFT_BOTTOM, text, FontId::proportional(14.0), pal().text_strong);
            }
        }
        // (two fingers turn to the view, not to building; a button let go of anywhere ends it)
        if pinch || released || alt {
            self.from = None;
        }

        self.draw();
        let Some(drawn) = &self.drawn else { return };
        let c = self.centre;
        let shot: Shot = (drawn.rev, self.show_roof, [self.yaw, self.pitch, self.scale, c.x, c.y, c.z].map(f32::to_bits), px);
        if self.shot.as_ref().is_none_or(|s| s.0 != shot) {
            let parts: Vec<&TriMesh> = drawn.parts.iter().filter(|(n, _)| self.show_roof || n != "Roof").map(|(_, t)| t).collect();
            let img = picture(&parts, &drawn.materials, &drawn.textures, &view);
            match &mut self.shot {
                Some((key, h)) => {
                    h.set(img, egui::TextureOptions::LINEAR);
                    *key = shot;
                }
                None => self.shot = Some((shot, ui.ctx().load_texture("build view", img, egui::TextureOptions::LINEAR))),
            }
        }
        if let Some((_, h)) = &self.shot {
            p.image(h.id(), rect, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
        }
        let colour = if self.tool == Tool::Erase { pal().warn } else { pal().accent };
        for m in marks {
            p.add(Shape::convex_polygon(m.map(to_ui).to_vec(), colour.gamma_multiply(0.35), Stroke::new(1.5, colour)));
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        if !self.takes_keys || ctx.egui_wants_keyboard_input() {
            return;
        }
        let (on, back, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y),
                i.consume_key(Modifiers::COMMAND, Key::Z),
                self.from.is_some() && i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if on {
            self.step_on();
        } else if back {
            self.step_back();
        }
        if esc {
            self.from = None;
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for t in Tool::ALL {
                if ui.selectable_label(self.tool == t, icons::labelled(t.icon(), t.label())).on_hover_text(t.hint()).clicked() {
                    self.tool = t;
                    self.from = None;
                    // (the roof would hide what is built under it)
                    self.show_roof = false;
                }
            }
            ui.separator();
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new(Icon::Undo.text(17.0))).on_hover_text(tr("Undo")).clicked() {
                self.step_back();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new(Icon::Redo.text(17.0))).on_hover_text(tr("Redo")).clicked() {
                self.step_on();
            }
            ui.separator();
            crate::theme::tick(ui, &mut self.show_roof, tr("Show the roof"));
            let above = self.pitch > 1.3;
            if ui.selectable_label(above, tr("From above")).clicked() {
                (self.yaw, self.pitch) = if above { (0.5, 0.75) } else { (0.0, 1.55) };
            }
        });
        ui.label(RichText::new(self.tool.hint()).color(pal().text_dim)).on_hover_text(tr("Right drag (or Alt + drag): turn the view, middle drag: move it, wheel: zoom"));
    }

    /// A row of materials as pictures; the one clicked.
    fn swatches(&mut self, ui: &mut egui::Ui, all: &[Finish], now: Finish) -> Option<Finish> {
        let mut picked = None;
        ui.horizontal_wrapped(|ui| {
            for f in all {
                let tex = self.swatches.entry(*f).or_insert_with(|| {
                    let img = f.picture();
                    ui.ctx().load_texture(f.file(), egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()), egui::TextureOptions::LINEAR)
                });
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
                ui.painter().image(tex.id(), rect, egui::Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), Color32::WHITE);
                let ring = if *f == now { Some(pal().accent) } else if resp.hovered() { Some(pal().text_strong) } else { None };
                if let Some(c) = ring {
                    ui.painter().rect_stroke(rect, 2.0, Stroke::new(2.0, c), egui::StrokeKind::Inside);
                }
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, *f == now, f.label()));
                if resp.on_hover_text(f.label()).clicked() {
                    picked = Some(*f);
                }
            }
        });
        picked
    }

    fn panel(&mut self, ui: &mut egui::Ui, actions: &mut Vec<Action>) {
        let title = |ui: &mut egui::Ui, text: &str| {
            ui.add_space(8.0);
            ui.label(RichText::new(text).strong().color(pal().text_strong));
        };
        title(ui, trc("a template", "Start from"));
        ui.horizontal(|ui| {
            if ui.button(icons::labelled(Icon::Bus, tr("Simple shelter"))).on_hover_text(tr("A shelter ready to use, to change as you like")).clicked() {
                self.note = None;
                self.start(Project { plan: Plan::shelter(), ..Project::default() });
            }
            if ui.button(icons::labelled(Icon::NewFile, tr("Empty"))).clicked() {
                self.note = None;
                self.start(Project::default());
            }
        });
        title(ui, tr("Wall material"));
        if let Some(f) = self.swatches(ui, &Finish::WALLS, self.wall) {
            self.wall = f;
        }
        title(ui, tr("Floor material"));
        if let Some(f) = self.swatches(ui, &Finish::FLOORS, self.floor) {
            self.floor = f;
        }
        title(ui, tr("Roof"));
        let before = self.now.plan.clone();
        ui.horizontal_wrapped(|ui| {
            for (k, text) in [(RoofKind::Flat, trc("a roof", "Flat")), (RoofKind::Gabled, tr("Two slopes")), (RoofKind::None, trc("a roof", "None"))] {
                ui.selectable_value(&mut self.now.plan.roof, k, text);
            }
        });
        if self.now.plan.roof != RoofKind::None {
            if let Some(f) = self.swatches(ui, &Finish::ROOFS, self.now.plan.roof_look) {
                self.now.plan.roof_look = f;
            }
            let plan = &mut self.now.plan;
            ui.add(egui::Slider::new(&mut plan.overhang, 0.15..=1.5).fixed_decimals(2).suffix(" m").text(tr("Overhang")));
            if plan.roof == RoofKind::Gabled {
                ui.add(egui::Slider::new(&mut plan.pitch, 5.0..=50.0).fixed_decimals(0).suffix("°").text(tr("Slope")));
                crate::theme::tick(ui, &mut plan.turned, tr("Ridge the other way"));
            }
            if plan.floor.is_empty() {
                ui.label(RichText::new(tr("The roof covers the floor: draw a floor first")).small().color(pal().text_dim));
            }
        }
        if self.now.plan != before {
            self.show_roof = true;
        }
        title(ui, tr("Heights"));
        let plan = &mut self.now.plan;
        ui.add(egui::Slider::new(&mut plan.floor_height, 0.05..=1.5).fixed_decimals(2).suffix(" m").text(tr("Platform")));
        ui.add(egui::Slider::new(&mut plan.wall_height, 2.3..=8.0).fixed_decimals(1).suffix(" m").text(tr("Walls")));
        title(ui, tr("Object"));
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            ui.add(egui::TextEdit::singleline(&mut self.now.name).hint_text(tr("Shelter")).desired_width(170.0));
        });
        crate::theme::tick(ui, &mut self.now.collision, tr("Buses and cars collide with it"));
        if let Some(n) = self.note {
            ui.label(RichText::new(n).color(pal().warn));
        }
        ui.add_space(8.0);
        let some = !self.now.plan.is_empty();
        let wide = Vec2::new(ui.available_width(), 32.0);
        let mut button = |ui: &mut egui::Ui, icon: Icon, text: &str, hint: &str, new: bool| {
            if ui.add_enabled(some, egui::Button::new(icons::labelled(icon, text)).min_size(wide)).on_hover_text(hint).clicked() {
                actions.push(Action::Construct(Ask::Save { new }));
            }
        };
        if self.now.rel.is_some() {
            button(ui, Icon::Save, tr("Save"), tr("Every copy of it on the maps changes"), false);
            button(ui, Icon::Duplicate, tr("Save as a new object"), tr("The one it came from stays as it is. Click on the map where the new one goes"), true);
        } else {
            button(ui, Icon::Save, tr("Save and put on the map"), tr("It becomes an object of the catalogue, for any map. Click on the map where it goes"), true);
        }
    }

    pub fn window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        if !self.open {
            self.takes_keys = false;
            return;
        }
        self.keys(ctx);
        let mut open = true;
        let screen = ctx.content_rect();
        let size = Vec2::new((screen.width() * 0.85).min(1300.0), (screen.height() - 110.0).min(820.0));
        let shown = egui::Window::new(tr("Build mode"))
            .id(egui::Id::new("build_mode"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .min_size(Vec2::new(520.0, 360.0))
            .default_size(size)
            .default_pos(egui::pos2(screen.center().x - size.x * 0.5, screen.top() + 40.0))
            .show(ctx, |ui| {
                self.toolbar(ui);
                ui.separator();
                let (room, side) = (ui.available_size(), 250.0);
                ui.horizontal_top(|ui| {
                    self.view(ui, Vec2::new((room.x - side - 12.0).max(200.0), room.y.max(200.0)));
                    egui::ScrollArea::vertical().id_salt("build panel").auto_shrink([false, false]).show(ui, |ui| {
                        // (one under the other: it stands in a row, whose way it would take)
                        ui.vertical(|ui| {
                            ui.set_width(side - 14.0);
                            ui.spacing_mut().slider_width = 100.0;
                            self.panel(ui, actions);
                        });
                    });
                });
            });
        if let Some(r) = &shown {
            let over = ctx.pointer_hover_pos().is_some_and(|p| r.response.rect.contains(p));
            self.takes_keys = over || ctx.memory(|m| m.focused().is_some()) && ctx.egui_wants_keyboard_input();
        }
        self.settle(ctx);
        if !open {
            self.open = false;
            self.from = None;
        }
    }
}

/// The place on the plane at height `z` seen at a pixel.
fn on_floor(view: &View, at: V2, z: f32) -> Vec3 {
    let o = view.at_pixel(at.x, at.y);
    // (the camera always looks down: `pitch` is held over nought)
    o + view.forward * ((z - o.z) / view.forward.z.min(-1e-3))
}

/// For an object made here, selected on the map: open it to go on building it.
pub fn object_section(ui: &mut egui::Ui, ed: &Editor, actions: &mut Vec<Action>) {
    let Some(m) = ed.mesh.as_ref().filter(|m| ed.selected == Some(m.inst) && m.src.build.is_some()) else { return };
    let b = egui::Button::new(icons::labelled(Icon::Construction, tr("Go on building it…"))).min_size(Vec2::new(ui.available_width(), 32.0));
    if ui.add(b).on_hover_text(tr("Opens it in the Build mode: its floor, walls, doors, windows and roof")).clicked() {
        actions.push(Action::Construct(Ask::Edit(m.rel.clone())));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Event;

    /// The view alone, filling the screen, driven as a person drives it.
    struct Run {
        ctx: egui::Context,
        b: Builder,
        time: f64,
        rect: egui::Rect,
    }

    impl Run {
        fn new() -> Run {
            let ctx = egui::Context::default();
            ctx.set_fonts(crate::icons::fonts());
            let mut r = Run { ctx, b: Builder { yaw: 0.0, pitch: 1.55, scale: 50.0, ..Default::default() }, time: 0.0, rect: egui::Rect::NOTHING };
            r.frame(vec![]);
            r.frame(vec![]);
            r
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 1.0 / 30.0;
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0))), time: Some(self.time), events, ..Default::default() };
            let (b, rect) = (&mut self.b, &mut self.rect);
            let _ = self.ctx.run_ui(input, |ui| {
                *rect = ui.available_rect_before_wrap();
                b.view(ui, rect.size());
                b.settle(ui.ctx());
            });
        }

        /// Where a place on the floor is on the screen.
        fn at(&self, x: f32, y: f32) -> Pos2 {
            let v = View::new(self.b.yaw, self.b.pitch, self.b.centre, self.b.scale, (self.rect.width() as u32, self.rect.height() as u32));
            let q = v.project(Vec3::new(x, y, self.b.now.plan.floor_height));
            self.rect.min + Vec2::new(q.x, q.y)
        }

        /// Pressed at one place of the floor, let go at another.
        fn drag(&mut self, a: (f32, f32), b: (f32, f32)) {
            let (a, b) = (self.at(a.0, a.1), self.at(b.0, b.1));
            let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            self.frame(vec![Event::PointerMoved(a)]);
            self.frame(vec![button(a, true)]);
            self.frame(vec![Event::PointerMoved(b)]);
            self.frame(vec![button(b, false)]);
            self.frame(vec![]);
            self.frame(vec![]);
        }
    }

    #[test]
    fn a_floor_a_wall_and_a_window_are_drawn_with_the_mouse_and_undone() {
        let mut r = Run::new();
        r.drag((-1.5, -0.5), (1.5, 0.5));
        assert_eq!(r.b.now.plan.floor.len(), 8);
        r.b.tool = Tool::Wall;
        r.drag((-2.0, 1.0), (2.0, 1.1));
        assert_eq!(r.b.now.plan.walls.len(), 4);
        r.b.tool = Tool::Window;
        r.drag((0.5, 1.0), (0.5, 1.0));
        let e = Edge { x: 0, y: 1, north: false };
        assert_eq!(r.b.now.plan.walls[&e].opening, Some(Opening::Window));
        // painted with one click, all of it
        r.b.tool = Tool::Paint;
        r.b.wall = Finish::Brick;
        r.drag((-1.5, 1.0), (-1.5, 1.0));
        assert!(r.b.now.plan.walls.values().all(|w| w.look == Finish::Brick));
        // each a step back
        r.b.step_back();
        r.b.step_back();
        assert_eq!(r.b.now.plan.walls[&e].opening, None);
        r.b.step_back();
        assert!(r.b.now.plan.walls.is_empty() && r.b.now.plan.floor.len() == 8);
        r.b.step_on();
        assert_eq!(r.b.now.plan.walls.len(), 4);
    }

    #[test]
    fn a_wall_is_picked_where_it_is_seen_from_the_side() {
        let mut b = Builder { yaw: 0.3, pitch: 0.5, ..Default::default() };
        b.now.plan = Plan::shelter();
        let v = View::new(b.yaw, b.pitch, b.centre, b.scale, (800, 600));
        let at = v.project(Vec3::new(0.5, 1.0, 1.5)).truncate();
        assert_eq!(b.hit(&v, at), Some(Hit::Wall(Edge { x: 0, y: 1, north: false })));
        let at = v.project(Vec3::new(-2.0, -1.0, 1.0)).truncate();
        assert_eq!(b.hit(&v, at), Some(Hit::Column((-2, -1))));
        let at = v.project(Vec3::new(0.5, -0.5, 0.15)).truncate();
        assert_eq!(b.hit(&v, at), Some(Hit::Floor((0, -1))));
    }
}
