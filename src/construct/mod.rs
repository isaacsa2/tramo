//! Shelters, stops and station buildings built on a grid of metres: a floor laid cell by cell,
//! walls along the grid's lines, doors and windows set into them, columns on its crossings, and
//! a roof that follows the floor by itself. What was built ([`Plan`]) is kept in the source of
//! the object it is saved as (`crate::editable`), so it opens again as it was left; its walls
//! are boxes put together and cut by the mesh crate's booleans, its roofs those of
//! `crate::building_gen`.
//!
//! The frame is the object's: x east, y north, z up, metres from its origin; its front is south.

mod look;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use glam::{DVec2, DVec3, Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use tramo_mesh::csg::{self, BoolOp};
use tramo_mesh::primitives::Primitive;
use tramo_mesh::{Face, Mesh, Model, Part};

use crate::building_gen::roof::{self, Face3};
use crate::building_gen::{poly, uv, Shape};
use crate::editable;
use crate::i18n::tr;
use crate::install::Roots;

pub use look::Finish;

/// The folder (below `Sceneryobjects\Tramo`) the constructions go in, for every map to use.
const FOLDER: &str = "Constructions";
/// How far from the origin one can build (cells each way).
pub const LIMIT: i32 = 40;
/// How thick a wall, a roof and a column are, and how high a door or window reaches.
const WALL: f32 = 0.12;
const ROOF: f32 = 0.15;
const COLUMN: f32 = 0.2;
const HEAD: f32 = 2.1;
const SILL: f32 = 0.9;
/// What is left of a metre of wall on each side of a door or window.
const JAMB: f32 = 0.07;
/// How far floors and walls reach into the ground, so a slope does not show under them.
const SINK: f32 = 0.5;

/// A cell of the floor by its south-west corner, or a crossing of the grid's lines.
pub type Cell = (i32, i32);

/// A metre of the grid's lines: from its corner to the next one east, or north.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Edge {
    pub x: i32,
    pub y: i32,
    pub north: bool,
}

impl Edge {
    /// The metre `n` further along the same line.
    fn step(self, n: i32) -> Edge {
        if self.north { Edge { y: self.y + n, ..self } } else { Edge { x: self.x + n, ..self } }
    }

    /// The cells on its two sides.
    pub fn cells(self) -> [Cell; 2] {
        [(self.x, self.y), if self.north { (self.x - 1, self.y) } else { (self.x, self.y - 1) }]
    }

    pub fn ends(self) -> [Cell; 2] {
        let b = self.step(1);
        [(self.x, self.y), (b.x, b.y)]
    }

    /// The box on it from `a` to `b` metres along, `half` to each side.
    fn slab(self, a: f32, b: f32, half: f32, z0: f32, z1: f32, look: Finish) -> Mesh {
        let p = Vec2::new(self.x as f32, self.y as f32);
        let (along, across) = if self.north { (Vec2::Y, Vec2::X) } else { (Vec2::X, Vec2::Y) };
        cuboid((p + along * a - across * half).extend(z0), (p + along * b + across * half).extend(z1), look)
    }

    /// The metres of line between two crossings, straight along the longer way; or, `room`, the
    /// four sides of the rectangle between them.
    pub fn between(a: Cell, b: Cell, room: bool) -> Vec<Edge> {
        let (x0, x1, y0, y1) = (a.0.min(b.0), a.0.max(b.0), a.1.min(b.1), a.1.max(b.1));
        let east = |y: i32| (x0..x1).map(move |x| Edge { x, y, north: false });
        let north = |x: i32| (y0..y1).map(move |y| Edge { x, y, north: true });
        let mut out: BTreeSet<Edge> = BTreeSet::new();
        if room {
            out.extend(east(y0).chain(east(y1)).chain(north(x0)).chain(north(x1)));
        } else if x1 - x0 >= y1 - y0 {
            out.extend(east(a.1));
        } else {
            out.extend(north(a.0));
        }
        out.into_iter().collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Opening {
    Door,
    Window,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wall {
    pub look: Finish,
    pub opening: Option<Opening>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoofKind {
    None,
    Flat,
    Gabled,
}

/// Everything a construction is made from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    #[serde(with = "pairs")]
    pub floor: BTreeMap<Cell, Finish>,
    #[serde(with = "pairs")]
    pub walls: BTreeMap<Edge, Wall>,
    pub columns: BTreeSet<Cell>,
    /// The floor's top above the ground, and the walls' height above it.
    pub floor_height: f32,
    pub wall_height: f32,
    pub roof: RoofKind,
    pub roof_look: Finish,
    /// How far the roof reaches over the floor's edge.
    pub overhang: f32,
    /// How steep a gabled roof is (degrees), and whether its ridge runs across the long side.
    pub pitch: f32,
    pub turned: bool,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan { floor: BTreeMap::new(), walls: BTreeMap::new(), columns: BTreeSet::new(), floor_height: 0.15, wall_height: 2.6, roof: RoofKind::Flat, roof_look: Finish::Metal, overhang: 0.3, pitch: 20.0, turned: false }
    }
}

/// Maps whose keys are not texts, kept in JSON as lists of pairs.
mod pairs {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<K: Serialize, V: Serialize, S: Serializer>(m: &BTreeMap<K, V>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(m)
    }

    pub fn deserialize<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<K, V>, D::Error> {
        Ok(Vec::<(K, V)>::deserialize(d)?.into_iter().collect())
    }
}

/// A box between two corners.
fn cuboid(lo: Vec3, hi: Vec3, look: Finish) -> Mesh {
    // (to a 65536th of a metre, which floats add up without rounding: faces of two walls that lie
    // on each other at a corner have to do so exactly, or the booleans leave a gap there)
    let [lo, hi] = [lo, hi].map(|p| (p * 65536.0).round() / 65536.0);
    let mut m = Primitive::Cube { size: hi - lo }.build();
    let foot = (lo + hi) * 0.5;
    m.transform(Mat4::from_translation(foot.with_z(lo.z)));
    for f in &mut m.faces {
        f.material = look as u32;
    }
    m
}

/// The closed body between a surface's faces (seen from above) moved to the heights `low` and
/// `high`.
fn body(faces: &[Face3], low: impl Fn(DVec3) -> f64, high: impl Fn(DVec3) -> f64, look: Finish) -> Mesh {
    let mut top = Mesh::default();
    for f in faces {
        let verts: Vec<u32> = f.pts.iter().map(|p| top.add_vertex(p.as_vec3())).collect();
        let uvs = vec![Vec2::ZERO; verts.len()];
        top.add_face(verts, uvs, look as u32);
    }
    top.weld(1e-4);
    let n = top.positions.len() as u32;
    let at = |z: f64, p: Vec3| p.with_z(z as f32);
    let mut m = Mesh::default();
    m.positions.extend(top.positions.iter().map(|p| at(high(p.as_dvec3()), *p)));
    m.positions.extend(top.positions.iter().map(|p| at(low(p.as_dvec3()), *p)));
    let inner: BTreeSet<(u32, u32)> = top.faces.iter().flat_map(|f| f.edges()).collect();
    for f in &top.faces {
        let mut under = Face::new(f.verts.iter().map(|v| v + n).collect(), f.uvs.clone(), look as u32);
        under.reverse();
        m.faces.push(under);
        for (a, b) in f.edges().filter(|(a, b)| !inner.contains(&(*b, *a))) {
            m.add_face(vec![a + n, b + n, b, a], vec![Vec2::ZERO; 4], look as u32);
        }
    }
    m.faces.extend(top.faces);
    m
}

/// The outlines of cells joined by their sides: the outer one counter-clockwise first, then the
/// holes, clockwise.
fn outlines(cells: &BTreeSet<Cell>) -> Vec<Vec<DVec2>> {
    let mut next: BTreeMap<Cell, Vec<Cell>> = BTreeMap::new();
    for &(x, y) in cells {
        for (beside, a, b) in [((x, y - 1), (x, y), (x + 1, y)), ((x + 1, y), (x + 1, y), (x + 1, y + 1)), ((x, y + 1), (x + 1, y + 1), (x, y + 1)), ((x - 1, y), (x, y + 1), (x, y))] {
            if !cells.contains(&beside) {
                next.entry(a).or_default().push(b);
            }
        }
    }
    let mut rings: Vec<Vec<DVec2>> = Vec::new();
    while let Some((&start, _)) = next.iter().find(|(_, v)| !v.is_empty()) {
        let (mut at, mut way) = (start, (0, 0));
        let mut ring = Vec::new();
        while let Some(v) = next.get_mut(&at).filter(|v| !v.is_empty()) {
            // (where two cells touch at a corner only: round the same cell, a turn to the left)
            let left = |to: &Cell| way.0 * (to.1 - at.1) - way.1 * (to.0 - at.0);
            let i = (0..v.len()).max_by_key(|i| left(&v[*i])).unwrap_or(0);
            let to = v.swap_remove(i);
            ring.push(DVec2::new(at.0 as f64, at.1 as f64));
            way = (to.0 - at.0, to.1 - at.1);
            at = to;
        }
        rings.extend(poly::clean(&ring, 0.05, 2.0));
    }
    rings.sort_by(|a, b| poly::area(b).total_cmp(&poly::area(a)));
    rings
}

impl Plan {
    /// Held to what can be built (a plan read from a file may say anything).
    pub fn held(mut self) -> Plan {
        let near = |x: i32, y: i32| (-LIMIT..=LIMIT).contains(&x) && (-LIMIT..=LIMIT).contains(&y);
        self.floor.retain(|c, _| near(c.0, c.1));
        self.walls.retain(|e, _| near(e.x, e.y));
        self.columns.retain(|c| near(c.0, c.1));
        let hold = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let d = Plan::default();
        self.floor_height = hold(self.floor_height, 0.05, 1.5, d.floor_height);
        self.wall_height = hold(self.wall_height, 2.3, 8.0, d.wall_height);
        self.overhang = hold(self.overhang, 0.15, 3.0, d.overhang);
        self.pitch = hold(self.pitch, 5.0, 50.0, d.pitch);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.floor.is_empty() && self.walls.is_empty() && self.columns.is_empty()
    }

    /// A shelter ready to use: a platform with its back and sides walled and glazed, columns at
    /// its open front, a flat roof.
    pub fn shelter() -> Plan {
        let mut p = Plan { wall_height: 2.5, ..Plan::default() };
        for x in -2..2 {
            for y in -1..1 {
                p.floor.insert((x, y), Finish::Paving);
            }
            p.walls.insert(Edge { x, y: 1, north: false }, Wall { look: Finish::Metal, opening: Some(Opening::Window) });
        }
        for x in [-2, 2] {
            p.walls.insert(Edge { x, y: 0, north: true }, Wall { look: Finish::Metal, opening: Some(Opening::Window) });
            p.columns.insert((x, -1));
        }
        p
    }

    /// Moved by whole cells so that it stands round its origin (a new object: it is put on the
    /// map by its origin; one on maps already keeps its own).
    pub fn centred(&self) -> Plan {
        let pts: Vec<Cell> = self.floor.keys().flat_map(|&(x, y)| [(x, y), (x + 1, y + 1)]).chain(self.walls.keys().flat_map(|e| e.ends())).chain(self.columns.iter().copied()).collect();
        let mid = |v: Vec<i32>| v.iter().min().zip(v.iter().max()).map_or(0, |(a, b)| (a + b).div_euclid(2));
        let (dx, dy) = (mid(pts.iter().map(|p| p.0).collect()), mid(pts.iter().map(|p| p.1).collect()));
        Plan {
            floor: self.floor.iter().map(|(&(x, y), f)| ((x - dx, y - dy), *f)).collect(),
            walls: self.walls.iter().map(|(e, w)| (Edge { x: e.x - dx, y: e.y - dy, ..*e }, *w)).collect(),
            columns: self.columns.iter().map(|&(x, y)| (x - dx, y - dy)).collect(),
            ..self.clone()
        }
    }

    /// The floor's cells in pieces joined by their sides.
    fn pieces(&self) -> Vec<BTreeSet<Cell>> {
        let mut left: BTreeSet<Cell> = self.floor.keys().copied().collect();
        let mut out = Vec::new();
        while let Some(c) = left.pop_first() {
            let mut piece = BTreeSet::from([c]);
            let mut todo = vec![c];
            while let Some((x, y)) = todo.pop() {
                for n in [(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)] {
                    if left.remove(&n) {
                        piece.insert(n);
                        todo.push(n);
                    }
                }
            }
            out.push(piece);
        }
        out
    }

    /// The floor joined to a cell and of the same finish.
    pub fn floor_like(&self, c: Cell) -> Vec<Cell> {
        let Some(look) = self.floor.get(&c) else { return Vec::new() };
        let alike = Plan { floor: self.floor.iter().filter(|(_, f)| *f == look).map(|(c, f)| (*c, *f)).collect(), ..Plan::default() };
        alike.pieces().into_iter().find(|p| p.contains(&c)).into_iter().flatten().collect()
    }

    /// The walls joined end to end to this one and of the same finish.
    pub fn walls_like(&self, e: Edge) -> Vec<Edge> {
        let Some(look) = self.walls.get(&e).map(|w| w.look) else { return Vec::new() };
        let mut left: BTreeSet<Edge> = self.walls.iter().filter(|(_, w)| w.look == look).map(|(e, _)| *e).collect();
        left.remove(&e);
        let (mut out, mut i) = (vec![e], 0);
        while i < out.len() {
            for (x, y) in out[i].ends() {
                for n in [Edge { x, y, north: false }, Edge { x, y, north: true }, Edge { x: x - 1, y, north: false }, Edge { x, y: y - 1, north: true }] {
                    if left.remove(&n) {
                        out.push(n);
                    }
                }
            }
            i += 1;
        }
        out
    }

    /// The top of each piece of roof, over its piece of floor and the overhang round it.
    fn roof_tops(&self) -> Vec<Vec<Face3>> {
        if self.roof == RoofKind::None {
            return Vec::new();
        }
        let over = self.overhang as f64;
        self.pieces()
            .iter()
            .map(|cells| {
                let rings = outlines(cells);
                let (lo, hi) = rings[0].iter().fold((DVec2::MAX, DVec2::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
                let (lo, hi) = (lo - over, hi + over);
                // (a yard or a bay too narrow for the overhang is covered over)
                let rings = roof::inset(&rings, -over).or_else(|| roof::inset(&rings[..1], -over)).unwrap_or_else(|| vec![vec![lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]]);
                let size = hi - lo;
                let (across, width) = if (size.y <= size.x) != self.turned { (DVec2::Y, size.y) } else { (DVec2::X, size.x) };
                // (the roof maker takes anything lower for a flat one)
                let height = if self.roof == RoofKind::Gabled { ((self.pitch as f64).to_radians().tan() * width * 0.5).max(0.21) } else { 0.0 };
                // (its underside meets the walls' top on the floor's edge, and falls on beyond it)
                let eaves = (self.floor_height + self.wall_height + ROOF) as f64 - over * height / (width * 0.5);
                let shape = if self.roof == RoofKind::Gabled { Shape::Gabled } else { Shape::Flat };
                roof::build(&roof::RoofIn { rings: &rings, eaves, height, shape, direction: Some(across), across: false, parapet: 0.0 }).faces
            })
            .collect()
    }

    fn floors(&self) -> Mesh {
        let z = self.floor_height;
        let mut m = Mesh::default();
        for (&(x, y), look) in &self.floor {
            let p = |dx: i32, dy: i32, z: f32| Vec3::new((x + dx) as f32, (y + dy) as f32, z);
            let mut quad = |pts: [Vec3; 4]| {
                let verts = pts.iter().map(|p| m.add_vertex(*p)).collect();
                m.add_face(verts, vec![Vec2::ZERO; 4], *look as u32);
            };
            quad([p(0, 0, z), p(1, 0, z), p(1, 1, z), p(0, 1, z)]);
            for (beside, a, b) in [((x, y - 1), (0, 0), (1, 0)), ((x + 1, y), (1, 0), (1, 1)), ((x, y + 1), (1, 1), (0, 1)), ((x - 1, y), (0, 1), (0, 0))] {
                if !self.floor.contains_key(&beside) {
                    quad([p(a.0, a.1, -SINK), p(b.0, b.1, -SINK), p(b.0, b.1, z), p(a.0, a.1, z)]);
                }
            }
        }
        m.weld(1e-4);
        m
    }

    /// The walls as one closed body a run, doors and windows cut out of it, and no higher than
    /// the roofs over them (`above`: what is over each roof's middle).
    fn wall_mesh(&self, above: &[Mesh], ridge: f32) -> Mesh {
        let top = self.floor_height + self.wall_height;
        let tall = |e: Edge| !above.is_empty() && e.cells().iter().any(|c| self.floor.contains_key(c));
        let same = |a: Edge, b: Edge| matches!((self.walls.get(&a), self.walls.get(&b)), (Some(p), Some(q)) if p.look == q.look) && tall(a) == tall(b);
        let mut runs = Vec::new();
        for (&e, w) in self.walls.iter().filter(|(e, _)| !same(e.step(-1), **e)) {
            let n = (1..).find(|n| !same(e.step(n - 1), e.step(*n))).unwrap_or(1);
            runs.push(e.slab(-WALL / 2.0, n as f32 + WALL / 2.0, WALL / 2.0, -SINK, if tall(e) { ridge } else { top }, w.look));
        }
        let walls = csg::boolean_many(&Mesh::default(), &runs, BoolOp::Union);
        // (the holes are apart from each other, so they are cut in one go)
        let mut holes = Mesh::default();
        for (e, w) in &self.walls {
            let Some(o) = w.opening else { continue };
            // (a door's threshold a hair under the floor, so the two do not flicker)
            let z0 = self.floor_height + if o == Opening::Door { -0.01 } else { SILL };
            holes.append(&e.slab(JAMB, 1.0 - JAMB, WALL / 2.0 + 0.005, z0, self.floor_height + HEAD, w.look), 0);
        }
        let walls = csg::boolean(&walls, &holes, BoolOp::Difference);
        csg::boolean_many(&walls, above, BoolOp::Difference)
    }

    fn column_mesh(&self, above: &[Mesh], ridge: f32) -> Mesh {
        let mut m = Mesh::default();
        for &(x, y) in &self.columns {
            let tall = !above.is_empty() && [(x, y), (x - 1, y), (x, y - 1), (x - 1, y - 1)].iter().any(|c| self.floor.contains_key(c));
            // (a hair over the walls' top, so the two do not flicker where there is no roof)
            let top = if tall { ridge } else { self.floor_height + self.wall_height + 0.01 };
            let (p, h) = (Vec3::new(x as f32, y as f32, 0.0), COLUMN / 2.0);
            m.append(&cuboid(p + Vec3::new(-h, -h, -SINK), p + Vec3::new(h, h, top), Finish::Metal), 0);
        }
        csg::boolean_many(&m, above, BoolOp::Difference)
    }

    /// The construction as meshes, a part for each kind of thing, glass last (see-through things
    /// are drawn over what was drawn before them).
    pub fn model(&self) -> Model {
        let tops = self.roof_tops();
        let mut roofs = Mesh::default();
        for t in &tops {
            roofs.append(&body(t, |p| p.z - ROOF as f64, |p| p.z, self.roof_look), 0);
        }
        let ridge = roofs.bounds().map_or(0.0, |b| b.1.z) + 0.5;
        // (under a gabled roof the walls rise to it: taller than it, what stands out cut off)
        let above: Vec<Mesh> = if self.roof == RoofKind::Gabled { tops.iter().map(|t| body(t, |p| p.z - ROOF as f64 * 0.5, |_| ridge as f64 + 0.5, self.roof_look)).collect() } else { Vec::new() };
        let (mut doors, mut glass) = (Mesh::default(), Mesh::default());
        for (e, w) in &self.walls {
            let z = self.floor_height;
            match w.opening {
                Some(Opening::Door) => doors.append(&e.slab(0.05, 0.95, 0.025, z, z + HEAD + 0.02, Finish::Door), 0),
                Some(Opening::Window) => glass.append(&e.slab(0.05, 0.95, 0.01, z + SILL - 0.02, z + HEAD + 0.02, Finish::Glass), 0),
                None => continue,
            };
        }
        let mut model = Model::default();
        for (name, mut mesh) in [("Floor", self.floors()), ("Walls", self.wall_mesh(&above, ridge)), ("Columns", self.column_mesh(&above, ridge)), ("Doors", doors), ("Roof", roofs), ("Glass", glass)] {
            if mesh.is_empty() {
                continue;
            }
            for i in 0..mesh.faces.len() {
                let n = mesh.face_normal(i);
                let look = Finish::ALL[mesh.faces[i].material as usize];
                let uvs = mesh.faces[i].verts.iter().map(|v| uv::project(mesh.positions[*v as usize], n, look.size())).collect();
                mesh.faces[i].uvs = uvs;
                mesh.faces[i].material = model.material_like(look.material());
            }
            model.parts.push(Part::new(name, mesh));
        }
        model
    }

    /// Whether a model is the one made from this plan, not worked on by hand since: by its parts'
    /// bounds and surfaces and its pictures (the booleans may cut the same wall into other faces
    /// another time).
    pub fn made(&self, model: &Model) -> bool {
        let own = self.model();
        let same = |a: &Mesh, b: &Mesh| {
            let area = |m: &Mesh| (0..m.faces.len()).map(|f| m.face_area(f)).sum::<f32>();
            let ends = |m: &Mesh| m.bounds().unwrap_or_default();
            let ((a0, a1), (b0, b1)) = (ends(a), ends(b));
            a0.distance(b0) < 1e-3 && a1.distance(b1) < 1e-3 && (area(a) - area(b)).abs() < 1e-3 * area(a).max(1.0)
        };
        own.parts.len() == model.parts.len()
            && own.parts.iter().zip(&model.parts).all(|(a, b)| a.name == b.name && b.modifiers.is_empty() && same(&a.mesh, &b.mesh))
            && own.materials.len() == model.materials.len()
            && own.materials.iter().all(|m| model.materials.contains(m))
    }
}

/// Write a construction as an object of the content folder: a new one, or `rel` again (its
/// lamps and whatever else was added to it kept). Its file as the maps name it.
pub fn save(roots: &Roots, rel: Option<&str>, name: &str, plan: &Plan, collision: bool) -> anyhow::Result<String> {
    if plan.is_empty() {
        anyhow::bail!("{}", tr("There is nothing built yet: draw a floor first"));
    }
    let name = if name.trim().is_empty() { tr("Shelter") } else { name.trim() };
    let rel = rel.map_or_else(|| editable::new_rel(roots, FOLDER, name), str::to_string);
    let mut src = editable::load(roots, &rel).unwrap_or_default();
    src.name = name.to_string();
    src.model = plan.model();
    src.collision = collision;
    src.build = Some(plan.clone());
    let tex = editable::folder_of(roots, &rel).0.join("texture");
    std::fs::create_dir_all(&tex)?;
    for f in Finish::ALL {
        let to = tex.join(f.file());
        if src.model.materials.iter().any(|m| m.texture.as_deref() == Some(f.file())) && !to.is_file() {
            std::fs::write(to, crate::import3d::textures::dds_dxt(&f.picture(), f.alpha()))?;
        }
    }
    editable::save(roots, &rel, &src)?;
    Ok(rel)
}
