//! The Roads tool's painted lines, put down on the map itself: click where a line starts and
//! where it ends, and it goes along the edge of the lane the two are on, round the bends and up
//! the climbs, or in a smooth curve through a junction. Stop lines, crossings, arrows and words
//! go down with one click. Each is a thin spline of its own over the asphalt (`mark_spline`),
//! plain OMSI content, with no lane for the traffic.

use super::*;
use crate::bay::RoadLine;
use crate::mark_spline::{is_mark, Paint, PaintStyle, Stamp};
use crate::road_maker::{WHITE as WHITE_PAINT, YELLOW as YELLOW_PAINT};

/// What the clicks paint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Solid,
    Dashed,
    Double,
    SolidDashed,
    /// Every line a road has: its middle, between its lanes and its edges.
    Road,
    Hatch,
    Stop,
    Crossing,
    Arrow,
    Word,
    Erase,
}

impl What {
    pub const ALL: [What; 11] = [What::Solid, What::Dashed, What::Double, What::SolidDashed, What::Road, What::Hatch, What::Stop, What::Crossing, What::Arrow, What::Word, What::Erase];

    pub fn label(self) -> &'static str {
        match self {
            What::Solid => trc("a painted line", "Solid"),
            What::Dashed => trc("a painted line", "Dashed"),
            What::Double => trc("a painted line", "Double"),
            What::SolidDashed => trc("a painted line", "Solid and dashed"),
            What::Road => trc("painted lines", "Whole road"),
            What::Hatch => trc("painted lines", "Hatching"),
            What::Stop => tr("Stop line"),
            What::Crossing => tr("Zebra crossing"),
            What::Arrow => trc("painted on a lane", "Arrow"),
            What::Word => trc("painted on a lane", "Word"),
            What::Erase => trc("painted lines", "Erase"),
        }
    }

    /// Painted from one click to another (else with one).
    pub fn two_clicks(self) -> bool {
        matches!(self, What::Solid | What::Dashed | What::Double | What::SolidDashed | What::Road | What::Hatch)
    }

    /// What the next click is for.
    fn hint(self, started: bool) -> &'static str {
        match self {
            What::Erase => tr("Click a painted line to take it away"),
            What::Stop => tr("Click a lane: the stop line goes across the lanes of its way"),
            What::Crossing => tr("Click a road: the crossing goes across it"),
            What::Arrow | What::Word => tr("Click a lane: it is painted in the middle, facing its traffic"),
            What::Road if started => tr("Click where the lines end along this road"),
            What::Road => tr("Click a road where its lines start"),
            _ if started => tr("Click where the line ends"),
            _ => tr("Click where the line starts. Shift+click a painted line gives it this look"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Colour {
    /// Yellow between the two ways of a road, white everywhere else, as in Brazil.
    Auto,
    White,
    Yellow,
}

#[derive(Debug, Clone)]
pub struct LineTool {
    pub on: bool,
    pub what: What,
    pub colour: Colour,
    /// The lines' width, a stop line's, how deep a crossing is and how wide the hatching (m).
    pub width: f32,
    pub stop: f32,
    pub depth: f32,
    pub hatch: f32,
    /// A dashed line's dash and the gap after it (m).
    pub dash: f32,
    pub gap: f32,
    /// The whole road's middle may be crossed: one dashed line, else a double solid one.
    pub overtaking: bool,
    /// The arrow's ways: left, straight on, right.
    pub ways: [bool; 3],
    pub word: String,
    pub others_were: bool,
    from: Option<Pin>,
    plan: Option<Result<Vec<(Mark, Vec<MapSpline>)>, &'static str>>,
    /// What the eraser (or a Shift+click) has under it.
    pub(super) under: Option<(TileKey, i64)>,
}

impl Default for LineTool {
    fn default() -> Self {
        LineTool { on: false, what: What::Solid, colour: Colour::Auto, width: 0.12, stop: 0.4, depth: 4.0, hatch: 2.0, dash: 2.0, gap: 4.0, overtaking: false, ways: [false, true, false], word: String::new(), others_were: false, from: None, plan: None, under: None }
    }
}

/// The word painted while none is typed.
pub fn usual_word() -> &'static str {
    trc("painted on a bus lane", "BUS")
}

/// A painted thing, as its spline type is written.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Mark {
    Line(Paint),
    Stamp(Stamp, [u8; 3]),
}

impl Mark {
    fn write(&self, content: &Path) -> anyhow::Result<String> {
        match self {
            Mark::Line(p) => p.write(content),
            Mark::Stamp(s, c) => s.write(content, *c),
        }
    }

    fn look(&self) -> (f32, [u8; 3]) {
        match self {
            Mark::Line(p) => (p.ribbon(), p.color),
            Mark::Stamp(s, c) => (s.size().0 * 0.4, *c),
        }
    }
}

/// A place clicked: on the surface, and the road it is on.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pin {
    pos: DVec3,
    /// The piece, how far along it and how far right of its line.
    road: Option<(TileKey, i64, f64, f64)>,
    /// The edge of a lane it was pulled to, and that the two ways meet there.
    edge: bool,
    middle: bool,
}

/// How far over the asphalt the paint lies (m).
const LIFT: f64 = 0.012;
/// How near the cursor the edge of a lane pulls it (m).
const PULL: f64 = 0.7;
/// The edge lines of a whole road lie this far inside the roadway's edge (m).
const INSIDE: f64 = 0.15;

/// A line a road's lanes end at.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Edge {
    /// How far right of the road's line.
    x: f64,
    /// The two ways part there.
    middle: bool,
    /// Lanes lie on both sides of it (else a kerb, or a strip between the two ways, does).
    shared: bool,
}

/// The lines its lanes end at, seen along a piece of a road type, from left to right.
fn edges(m: &crate::assets::SplineModel, mirror: bool) -> Vec<Edge> {
    let lanes = lanes(m, mirror);
    let mut v = Vec::new();
    for i in 0..lanes.len() {
        let (l, r) = sides(&lanes, i);
        let other = |j: Option<usize>| j.and_then(|j| lanes.get(j)).is_some_and(|n| n.1 != lanes[i].1);
        if i == 0 || !beside(&lanes, i - 1) {
            v.push(Edge { x: l, middle: other(i.checked_sub(1)), shared: false });
        }
        v.push(Edge { x: r, middle: other(Some(i + 1)), shared: beside(&lanes, i) });
    }
    v
}

/// Lane `i` and the next one meet (there is no strip between them).
fn beside(lanes: &[Lane], i: usize) -> bool {
    lanes.get(i + 1).is_some_and(|n| n.0 - lanes[i].0 < (n.2 + lanes[i].2) / 2.0 / 0.9 + 1.0)
}

/// Where lane `i` ends on its left and its right: half way to the lane it meets, else by its
/// width (a lane's own leaves the lines beside it free).
fn sides(lanes: &[Lane], i: usize) -> (f64, f64) {
    let (x, _, w) = lanes[i];
    let left = (i > 0 && beside(lanes, i - 1)).then(|| (x - lanes[i - 1].0) / 2.0);
    let right = beside(lanes, i).then(|| (lanes[i + 1].0 - x) / 2.0);
    let own = left.or(right).unwrap_or(w / 0.9 / 2.0);
    (x - left.unwrap_or(own), x + right.unwrap_or(own))
}

/// A street lane: where its middle is (right of the road's line), its way (0 along the piece, 1
/// against it, 2 both), its width.
type Lane = (f64, i32, f64);

/// The street lanes from left to right.
fn lanes(m: &crate::assets::SplineModel, mirror: bool) -> Vec<Lane> {
    let mut v: Vec<Lane> = (m.def.paths.iter().filter(|p| p.kind == 0))
        .map(|p| {
            let (x, d) = (p.start[0] as f64, p.direction);
            // (a mirrored spline's lanes run the other way)
            if mirror { (-x, if d < 2 { 1 - d } else { d }, p.width as f64) } else { (x, d, p.width as f64) }
        })
        .collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    // (a bay's lane laid over the one beside it is no lane of its own)
    v.dedup_by(|b, a| (a.0 - b.0).abs() < 1.0);
    v
}

/// How high over its line a road type's surface is `x` m right of it.
fn surface(m: &crate::assets::SplineModel, mirror: bool, x: f64) -> f64 {
    let x = if mirror { -x } else { x } as f32;
    let on = m.def.profiles.iter().flat_map(|p| p.points.windows(2)).filter(|w| w[1].x - w[0].x > 1e-4 && x >= w[0].x - 0.01 && x <= w[1].x + 0.01);
    on.map(|w| w[0].z + (w[1].z - w[0].z) * ((x - w[0].x) / (w[1].x - w[0].x)).clamp(0.0, 1.0)).filter(|z| (-8.0..2.0).contains(z)).reduce(f32::max).unwrap_or(0.0) as f64
}

/// A spline over `road` from `from` to `to` along it, `x` m right of its line and `h` over it,
/// round its bends and up its climbs (None: a bend is too tight on its inner side).
fn along(road: &RoadLine, from: f64, to: f64, x: f64, h: f64) -> Option<Vec<MapSpline>> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for (begins, c) in &road.pieces {
        let (l0, l1) = ((from - begins).max(0.0), (to - begins).min(c.length));
        if l1 - l0 < 0.02 {
            continue;
        }
        let radius = if c.radius == 0.0 { 0.0 } else { c.radius - x };
        if c.radius != 0.0 && (radius.abs() < 1.0 || radius.signum() != c.radius.signum()) {
            return None;
        }
        let length = (l1 - l0) * if c.radius == 0.0 { 1.0 } else { radius / c.radius };
        let (a, b) = (c.offset_point(l0, x, h + LIFT), c.offset_point(l1, x, h + LIFT));
        let k = (l1 - l0) / length * 100.0;
        out.push(MapSpline { pos: [a.x, a.y, a.z], heading: roads::norm_deg(c.heading_at(l0)), length, radius, is_h: true, delta_h: Some(b.z - a.z), grad_start: c.slope_at(l0) * k, grad_end: c.slope_at(l1) * k, cant_start: c.cant_at(l0), cant_end: c.cant_at(l1), tex_offset: at, map_chain_offset: Some(at), ..Default::default() });
        at += length;
    }
    Some(out)
}

/// The same pieces run the other way, their picture from its start again.
fn turned(pieces: &[MapSpline]) -> Vec<MapSpline> {
    let mut at = 0.0;
    pieces
        .iter()
        .rev()
        .map(|p| {
            let r = reshape::reversed(p, DVec2::ZERO, at);
            at += p.length;
            r
        })
        .collect()
}

/// A straight spline across `road` at `at`, from `x0` to `x1` right of its line.
fn across(road: &RoadLine, at: f64, (x0, h0): (f64, f64), (x1, h1): (f64, f64)) -> Option<MapSpline> {
    let (begins, c) = road.pieces.iter().rfind(|(b, _)| *b <= at + 1e-6)?;
    let s = (at - begins).clamp(0.0, c.length);
    let (a, b) = (c.offset_point(s, x0, h0 + LIFT), c.offset_point(s, x1, h1 + LIFT));
    let length = (b - a).truncate().length();
    let g = (b.z - a.z) / length.max(0.01) * 100.0;
    // (its right is back along the road: it leans as the road climbs)
    let cant = c.slope_at(s) * 100.0;
    (length > 0.3).then(|| MapSpline { pos: [a.x, a.y, a.z], heading: roads::norm_deg(c.heading_at(s) + 90.0), length, is_h: true, delta_h: Some(b.z - a.z), grad_start: g, grad_end: g, cant_start: cant, cant_end: cant, map_chain_offset: Some(0.0), ..Default::default() })
}

/// The line between two places not along one lane edge: as the roads there run, in two arcs, else
/// straight.
fn between(a: DVec2, ha: Option<f64>, b: DVec2, hb: Option<f64>) -> Vec<Seg> {
    let way = b - a;
    // (along its road towards the other end)
    let facing = |h: f64| if roads::dir(h).dot(way) >= 0.0 { h } else { roads::norm_deg(h + 180.0) };
    let (ha, hb) = (ha.map(facing), hb.map(facing));
    let bent = match (ha, hb) {
        (Some(p), Some(q)) => roads::biarc(a, p, b, q),
        (Some(p), None) => roads::arc_to(a, p, b).map(|s| vec![s]),
        (None, Some(q)) => roads::arc_to(b, roads::norm_deg(q + 180.0), a).map(|s| vec![roads::reverse(&s)]),
        (None, None) => None,
    };
    let bent = bent.filter(|s| roads::total_length(s) < way.length() * 1.6);
    bent.or_else(|| roads::straight(a, b).map(|s| vec![s])).unwrap_or_default()
}

impl Editor {
    pub fn set_line_tool(&mut self, on: bool) {
        self.set_draw_mode(self.way_to_draw);
        self.line_tool.on = on;
    }

    pub(super) fn painting_lines(&self) -> bool {
        self.line_tool.on && self.acts_as() == Tool::Roads && !self.drawing_paths()
    }

    /// What the next click of the Lines tool is for.
    pub fn line_hint(&self) -> Option<&'static str> {
        self.painting_lines().then(|| match &self.line_tool.plan {
            Some(Err(why)) => *why,
            _ => self.line_tool.what.hint(self.line_tool.from.is_some()),
        })
    }

    pub(super) fn line_started(&self) -> bool {
        self.painting_lines() && self.line_tool.from.is_some()
    }

    /// The line begun called off (a right click, Esc): true when there was one.
    pub(super) fn line_back(&mut self) -> bool {
        self.line_tool.plan = None;
        self.line_tool.from.take().is_some()
    }

    /// The road through a piece as one line, with how its type banks.
    fn road_line(&self, assets: &mut Assets, k: TileKey, id: i64) -> Option<(RoadLine, crate::pocket::Chain)> {
        let doc = self.doc.as_ref()?;
        let chain = crate::pocket::chain_of(doc, k, id);
        let pieces = chain.iter().filter_map(|&(ck, cid, at)| {
            let s = doc.spline(ck, cid)?;
            let c = omsi_geometry::SplineCurve::from_map(s, tile_origin(ck));
            Some((at, match assets.spline(&s.file) {
                Some(m) => c.with_sli(&m.def),
                None => c,
            }))
        }).collect();
        Some((RoadLine { pieces }, chain))
    }

    /// The place at `p`: pulled to the edge of a lane near it (not while nothing snaps), on a
    /// road where there is one, else on whatever is there.
    fn line_pin(&self, assets: &mut Assets, p: DVec2) -> Option<Pin> {
        let doc = self.doc.as_ref()?;
        let pulls = self.snap_roads && !self.ctrl_held;
        let mut best: Option<(f64, Pin)> = None;
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 1e-3) {
                if !roads::can_reach(org + DVec2::new(s.pos[0], s.pos[1]), s.length, p, 30.0) {
                    continue;
                }
                let Some(m) = assets.spline(&s.file).filter(|m| m.joinable() && !m.is_track()) else { continue };
                let Some((at, side)) = selection::on_spline(s, org, p) else { continue };
                if side.abs() > m.half_width as f64 + PULL {
                    continue;
                }
                let c = omsi_geometry::SplineCurve::from_map(s, org).with_sli(&m.def);
                // (the last metre of a piece: its very end, where a junction begins)
                let at = if at < 1.0 { 0.0 } else if at > s.length - 1.0 { s.length } else { at };
                let pin = |x: f64, edge: bool, middle: bool| Pin { pos: c.offset_point(at, x, surface(&m, s.mirror, x)), road: Some((*k, s.id, at, x)), edge, middle };
                let mut found = if pulls { edges(&m, s.mirror).into_iter().map(|e| pin(e.x, true, e.middle)).map(|q| ((q.pos.truncate() - p).length(), q)).filter(|q| q.0 < PULL).min_by(|a, b| a.0.total_cmp(&b.0)) } else { None };
                if found.is_none() {
                    let q = pin(side, false, false);
                    // (beyond its end: not on it. After every edge that pulls)
                    found = Some(((q.pos.truncate() - p).length(), q)).filter(|q| q.0 < 1.1 && side.abs() <= m.half_width as f64).map(|q| (q.0 + PULL, q.1));
                }
                if let Some(f) = found.filter(|f| best.is_none_or(|b| f.0 < b.0)) {
                    best = Some(f);
                }
            }
        }
        best.map(|b| b.1).or_else(|| {
            let q = self.snap_point(p);
            doc.tiles.contains_key(&tile_of(q)).then(|| Pin { pos: DVec3::new(q.x, q.y, cover_z(doc, assets, true, q)), road: None, edge: false, middle: false })
        })
    }

    /// The painted line or sign at `p`.
    fn mark_at(&self, assets: &mut Assets, p: DVec2) -> Option<(TileKey, i64)> {
        let doc = self.doc.as_ref()?;
        let mut best: Option<(f64, (TileKey, i64))> = None;
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            for s in t.tile.splines.iter().filter(|s| !s.deleted && is_mark(&s.file)) {
                if !roads::can_reach(org + DVec2::new(s.pos[0], s.pos[1]), s.length, p, 6.0) {
                    continue;
                }
                let half = assets.spline(&s.file).map_or(0.1, |m| m.half_width as f64);
                let Some((at, side)) = selection::on_spline(s, org, p) else { continue };
                let c = omsi_geometry::SplineCurve::from_map(s, org);
                let d = (c.point_at(at).truncate() - p).length();
                if side.abs() < half + 0.4 && d < half + 0.6 && best.is_none_or(|b| d - half < b.0) {
                    best = Some((d - half, (*k, s.id)));
                }
            }
        }
        best.map(|b| b.1)
    }

    fn paint_of(&self, what: What, middle: bool) -> Paint {
        let t = &self.line_tool;
        let color = match t.colour {
            Colour::Auto if middle => YELLOW_PAINT,
            Colour::Auto | Colour::White => WHITE_PAINT,
            Colour::Yellow => YELLOW_PAINT,
        };
        let line = |style: PaintStyle| Paint { style, color, width: t.width, dash: t.dash, gap: t.gap };
        match what {
            What::Dashed => line(PaintStyle::Dashed),
            What::Double => line(PaintStyle::Double),
            What::SolidDashed => line(PaintStyle::SolidDashed),
            What::Hatch => Paint { style: PaintStyle::Hatch, color, width: t.hatch, dash: 0.4, gap: 1.2 },
            What::Stop => Paint { width: t.stop, ..line(PaintStyle::Solid) },
            What::Crossing => Paint { style: PaintStyle::Zebra, color, width: t.depth, dash: 0.4, gap: 0.6 },
            _ => line(PaintStyle::Solid),
        }
    }

    /// What a click at the cursor paints, worked out while it moves.
    pub(super) fn plan_lines(&mut self, assets: &mut Assets) {
        self.line_tool.plan = None;
        self.line_tool.under = None;
        let Some(p) = self.cursor.map(|c| c.truncate()) else { return };
        if self.line_tool.what == What::Erase || (self.shift_held && self.line_tool.from.is_none()) {
            self.line_tool.under = self.mark_at(assets, p);
            return;
        }
        let Some(pin) = self.line_pin(assets, p) else { return };
        self.road_snap = pin.edge.then(|| Anchor { pos: pin.pos, heading: self.pin_heading(&pin).unwrap_or(0.0), ..Default::default() });
        self.line_tool.plan = match (self.line_tool.what.two_clicks(), self.line_tool.from) {
            (true, None) => None,
            (true, Some(a)) => Some(self.line_from_to(assets, &a, &pin)),
            (false, _) => Some(self.sign_at(assets, &pin)),
        };
    }

    fn pin_heading(&self, p: &Pin) -> Option<f64> {
        let (k, id, at, _) = p.road?;
        Some(roads::norm_deg(omsi_geometry::SplineCurve::from_map(self.doc.as_ref()?.spline(k, id)?, tile_origin(k)).heading_at(at)))
    }

    /// The line from one place to the other.
    fn line_from_to(&self, assets: &mut Assets, a: &Pin, b: &Pin) -> Result<Vec<(Mark, Vec<MapSpline>)>, &'static str> {
        let doc = self.doc.as_ref().ok_or("")?;
        let what = self.line_tool.what;
        // both on one road: its lengths along it, and what they are on
        let one_road = a.road.zip(b.road).and_then(|(ra, rb)| {
            let (road, chain) = self.road_line(assets, ra.0, ra.1)?;
            let at = |r: (TileKey, i64, f64, f64)| chain.iter().find(|c| c.1 == r.1).map(|c| c.2 + r.2);
            Some((at(ra)?, at(rb)?, road, chain, ra, rb))
        });
        if what == What::Road {
            let (sa, sb, road, chain, ra, _) = one_road.ok_or(tr("Both ends must be on one road"))?;
            let s = doc.spline(ra.0, ra.1).ok_or("")?;
            let m = assets.spline(&s.file).ok_or("")?;
            // (as far as the road is of one type)
            let alike = |id: i64, k: TileKey| doc.spline(k, id).is_some_and(|n| n.file.eq_ignore_ascii_case(&s.file) && n.mirror == s.mirror);
            let i = chain.iter().position(|c| c.1 == ra.1).ok_or("")?;
            let first = (0..=i).rev().take_while(|j| alike(chain[*j].1, chain[*j].0)).last().unwrap_or(i);
            let last = (i..chain.len()).take_while(|j| alike(chain[*j].1, chain[*j].0)).last().unwrap_or(i);
            let ends = (chain[first].2, chain.get(last + 1).map_or(road.total(), |c| c.2));
            let (from, to) = (sa.min(sb).max(ends.0), sa.max(sb).min(ends.1));
            if to - from < 1.0 {
                return Err(tr("Click farther along the road"));
            }
            let all = edges(&m, s.mirror);
            if all.len() < 2 {
                return Err(tr("This road has no lanes to paint lines between"));
            }
            let mut out = Vec::new();
            let lanes = lanes(&m, s.mirror);
            for e in &all {
                let (x, what) = if !e.shared {
                    // (on the side of its lanes)
                    let lane = lanes.iter().map(|l| l.0).min_by(|a, b| (a - e.x).abs().total_cmp(&(b - e.x).abs())).unwrap_or(0.0);
                    (e.x + INSIDE * (lane - e.x).signum(), What::Solid)
                } else if e.middle && !self.line_tool.overtaking {
                    (e.x, What::Double)
                } else {
                    (e.x, What::Dashed)
                };
                let pieces = along(&road, from, to, x, surface(&m, s.mirror, x)).ok_or(tr("The bend is too tight for a line there"))?;
                out.push((Mark::Line(self.paint_of(what, e.middle)), pieces));
            }
            return Ok(out);
        }
        let mark = Mark::Line(self.paint_of(what, a.middle && (b.middle || b.road.is_none())));
        if let Some((sa, sb, road, _, ra, rb)) = &one_road {
            // (along the road, at the distance from its middle where the line began)
            if (ra.3 - rb.3).abs() < 0.35 && (sa - sb).abs() > 0.5 {
                let s = doc.spline(ra.0, ra.1).ok_or("")?;
                let m = assets.spline(&s.file).ok_or("")?;
                let mut pieces = along(road, sa.min(*sb), sa.max(*sb), ra.3, surface(&m, s.mirror, ra.3)).ok_or(tr("The bend is too tight for a line there"))?;
                // (drawn back along the road, its right side is the other one)
                pieces.iter_mut().for_each(|p| p.mirror = sb < sa);
                return Ok(vec![(mark, pieces)]);
            }
        }
        let segs = between(a.pos.truncate(), self.pin_heading(a), b.pos.truncate(), self.pin_heading(b));
        let total = roads::total_length(&segs);
        if segs.is_empty() || total < 0.5 {
            return Err(tr("Click farther away"));
        }
        if total > 300.0 {
            return Err(tr("Too far: click along the road, or nearer"));
        }
        // the height of what it lies on at every joint (from one end to the other while shown)
        let pieces = roads::split(&segs, 10.0);
        let mut z = vec![a.pos.z];
        let mut done = 0.0;
        for p in &pieces {
            done += p.length;
            z.push(a.pos.z + (b.pos.z - a.pos.z) * done / total);
        }
        let mut at = 0.0;
        let line = pieces.iter().enumerate().map(|(i, p)| {
            let g = (z[i + 1] - z[i]) / p.length * 100.0;
            let s = MapSpline { pos: [p.start.x, p.start.y, z[i] + LIFT], heading: p.heading, length: p.length, radius: p.radius, is_h: true, delta_h: Some(z[i + 1] - z[i]), grad_start: g, grad_end: g, tex_offset: at, map_chain_offset: Some(at), ..Default::default() };
            at += p.length;
            s
        }).collect();
        Ok(vec![(mark, line)])
    }

    /// A stop line, a crossing, an arrow or a word where the cursor is on a road.
    fn sign_at(&self, assets: &mut Assets, p: &Pin) -> Result<Vec<(Mark, Vec<MapSpline>)>, &'static str> {
        let none = tr("Point at a road");
        let (k, id, at, x) = p.road.ok_or(none)?;
        let doc = self.doc.as_ref().ok_or("")?;
        let s = doc.spline(k, id).ok_or("")?;
        let m = assets.spline(&s.file).ok_or("")?;
        let (road, chain) = self.road_line(assets, k, id).ok_or("")?;
        let at = at + chain.iter().find(|c| c.1 == id).map_or(0.0, |c| c.2);
        let lanes = lanes(&m, s.mirror);
        // (pulled to a line between two lanes, the cursor says which one is meant)
        let x = self.cursor.and_then(|c| selection::on_spline(s, tile_origin(k), c.truncate())).map_or(x, |q| q.1);
        let lane = (0..lanes.len()).min_by(|a, b| (lanes[*a].0 - x).abs().total_cmp(&(lanes[*b].0 - x).abs())).ok_or(none)?;
        let h = |x: f64| (x, surface(&m, s.mirror, x));
        match self.line_tool.what {
            What::Stop => {
                let way = lanes[lane].1;
                let first = (0..=lane).rev().take_while(|i| lanes[*i].1 == way).last().unwrap_or(lane);
                let last = (lane..lanes.len()).take_while(|i| lanes[*i].1 == way).last().unwrap_or(lane);
                let line = across(&road, at, h(sides(&lanes, first).0 + 0.1), h(sides(&lanes, last).1 - 0.1)).ok_or(none)?;
                Ok(vec![(Mark::Line(self.paint_of(What::Stop, false)), vec![line])])
            }
            What::Crossing => {
                let line = across(&road, at, h(sides(&lanes, 0).0 + 0.2), h(sides(&lanes, lanes.len() - 1).1 - 0.2)).ok_or(none)?;
                Ok(vec![(Mark::Line(self.paint_of(What::Crossing, false)), vec![line])])
            }
            what => {
                let stamp = if what == What::Arrow { Stamp::Arrow(self.line_tool.ways) } else { Stamp::Word(if self.line_tool.word.trim().is_empty() { usual_word() } else { self.line_tool.word.trim() }.to_string()) };
                if stamp == Stamp::Arrow([false; 3]) {
                    return Err(tr("Choose which ways the arrow shows first"));
                }
                let long = stamp.size().1 as f64;
                if road.total() < long {
                    return Err(tr("The road is too short for that"));
                }
                let from = (at - long / 2.0).clamp(0.0, road.total() - long);
                let (x, h) = h(lanes[lane].0);
                let pieces = along(&road, from, from + long, x, h).ok_or(tr("The bend is too tight for a line there"))?;
                let pieces = if lanes[lane].1 == 1 { turned(&pieces) } else { pieces };
                Ok(vec![(Mark::Stamp(stamp, self.paint_of(What::Solid, false).color), pieces)])
            }
        }
    }

    pub(super) fn line_click(&mut self, assets: &mut Assets, shift: bool) {
        self.shift_held = shift;
        self.plan_lines(assets);
        let what = self.line_tool.what;
        if what == What::Erase || (shift && self.line_tool.from.is_none()) {
            let Some((k, id)) = self.line_tool.under.take() else {
                self.toast(tr("There is no painted line there"));
                return;
            };
            return if what == What::Erase { self.erase_mark(k, id) } else { self.repaint_mark(k, id) };
        }
        if what.two_clicks() && self.line_tool.from.is_none() {
            let pin = self.cursor.and_then(|c| self.line_pin(assets, c.truncate()));
            if what == What::Road && pin.is_some_and(|p| p.road.is_none()) {
                self.toast(tr("Point at a road"));
                return;
            }
            self.line_tool.from = pin;
            return;
        }
        match self.line_tool.plan.take() {
            Some(Ok(mut plan)) => {
                self.lay_on_surface(assets, &mut plan);
                if self.lay_marks(assets, plan) {
                    self.line_tool.from = None;
                }
            }
            Some(Err(why)) => self.error(why),
            None => {}
        }
    }

    /// A line through a junction or over anything else but along its road: at every joint as high
    /// as what it lies on.
    fn lay_on_surface(&self, assets: &mut Assets, plan: &mut [(Mark, Vec<MapSpline>)]) {
        let [(Mark::Line(_), pieces)] = plan else { return };
        if pieces.len() < 2 || pieces.iter().any(|p| p.mirror) || !matches!(self.line_tool.what, What::Solid | What::Dashed | What::Double | What::SolidDashed | What::Hatch) {
            return;
        }
        for i in 1..pieces.len() {
            let at = DVec2::new(pieces[i].pos[0], pieces[i].pos[1]);
            let (planned, real) = (pieces[i].pos[2], self.line_pin(assets, at).map_or(0.0, |p| p.pos.z) + LIFT);
            // (not up onto a bridge over it, nor a roof)
            if (planned - real).abs() > 0.5 || (planned - real).abs() < 0.02 {
                continue;
            }
            pieces[i].pos[2] = real;
            for (j, s) in [(i - 1, 1.0), (i, -1.0)] {
                let p = &mut pieces[j];
                let d = p.delta_h.unwrap_or(0.0) + (real - planned) * s;
                let g = d / p.length * 100.0;
                (p.delta_h, p.grad_start, p.grad_end) = (Some(d), g, g);
            }
        }
    }

    /// The marks written and laid, each a chain of its own; one undo step.
    fn lay_marks(&mut self, assets: &mut Assets, plan: Vec<(Mark, Vec<MapSpline>)>) -> bool {
        let Some(content) = self.content_dir.clone() else {
            self.error(tr("There is no content folder to write the line into"));
            return false;
        };
        let Some(doc) = self.doc.as_ref() else { return false };
        if plan.iter().flat_map(|p| &p.1).any(|s| !doc.tiles.contains_key(&tile_of(DVec2::new(s.pos[0], s.pos[1])))) {
            self.error(tr("The line leaves the map"));
            return false;
        }
        let mut lines = Vec::new();
        crate::hot::own_change();
        for (mark, pieces) in plan {
            match mark.write(&content) {
                Ok(rel) => lines.push((rel, pieces)),
                Err(e) => {
                    self.error(format!("{e}"));
                    return false;
                }
            }
        }
        assets.forget_failed();
        self.history.begin(tr("Paint lines"));
        let doc = self.doc.as_mut().unwrap();
        self.history.touch_global(doc);
        for (rel, pieces) in lines {
            let ids: Vec<i64> = pieces.iter().map(|_| doc.new_id()).collect();
            for (i, mut s) in pieces.into_iter().enumerate() {
                let k = tile_of(DVec2::new(s.pos[0], s.pos[1]));
                let org = tile_origin(k);
                s.file = rel.clone();
                (s.pos[0], s.pos[1]) = (s.pos[0] - org.x, s.pos[1] - org.y);
                s.id = ids[i];
                s.prev_id = if i > 0 { ids[i - 1] } else { 0 };
                s.next_id = ids.get(i + 1).copied().unwrap_or(0);
                self.history.touch_tile(doc, k);
                let t = doc.tiles.get_mut(&k).unwrap();
                t.tile.splines.push(s);
                t.touch_content();
            }
        }
        self.history.commit();
        true
    }

    fn erase_mark(&mut self, k: TileKey, id: i64) {
        let all = self.whole_road(k, id);
        let Some(doc) = self.doc.as_mut() else { return };
        self.history.begin(tr("Erase a painted line"));
        for s in all {
            let Sel::Spline(k, id) = s else { continue };
            self.history.touch_tile(doc, k);
            doc.delete_spline(k, id);
        }
        self.history.commit();
    }

    /// A painted line given the look chosen (a sign stays one).
    fn repaint_mark(&mut self, k: TileKey, id: i64) {
        let what = self.line_tool.what;
        let Some(s) = self.doc.as_ref().and_then(|d| d.spline(k, id)) else { return };
        let file = s.file.to_lowercase();
        let sign = ["mark_arrow", "mark_word", "mark_zebra"].iter().any(|n| file.contains(n));
        if sign || !what.two_clicks() || what == What::Road {
            self.toast(tr("Choose a kind of line, then Shift+click a painted line"));
            return;
        }
        // (the middle of a road is known by its colour)
        let middle = file.contains(&format!("_{:02x}{:02x}{:02x}_", YELLOW_PAINT[0], YELLOW_PAINT[1], YELLOW_PAINT[2]));
        let paint = self.paint_of(what, middle);
        let Some(content) = self.content_dir.clone() else { return };
        crate::hot::own_change();
        match paint.write(&content) {
            Ok(rel) => {
                let all = self.whole_road(k, id);
                let Some(doc) = self.doc.as_mut() else { return };
                self.history.begin(tr("Repaint a line"));
                for s in all {
                    let Sel::Spline(k, id) = s else { continue };
                    self.history.touch_tile(doc, k);
                    let Some(t) = doc.tiles.get_mut(&k) else { continue };
                    if let Some(s) = t.tile.splines.iter_mut().find(|s| s.id == id) {
                        s.file = rel.clone();
                    }
                    t.touch_content();
                }
                self.history.commit();
            }
            Err(e) => self.error(format!("{e}")),
        }
    }

    /// The line to come, the dots it can start from, and what the eraser would take.
    pub(super) fn line_extras(&self, x: &mut FrameExtras, cam: &crate::camera::Camera, assets: &mut Assets, w: f32) {
        let Some(doc) = self.doc.as_ref().filter(|_| self.painting_lines() && self.cursor_in_view) else { return };
        let ribbon_of = |s: &MapSpline, org: DVec2, width: f32, color: [f32; 4], out: &mut Vec<OverlayPoint>| {
            let c = omsi_geometry::SplineCurve::from_map(s, org);
            let n = (s.length / 1.5).ceil().max(1.0) as usize;
            let pts: Vec<DVec3> = (0..=n).map(|i| c.point_at(s.length * i as f64 / n as f64) + DVec3::Z * 0.08).collect();
            band(out, &pts, width.max(w * 0.5) as f64, color);
        };
        if let Some(Ok(plan)) = &self.line_tool.plan {
            for (mark, pieces) in plan {
                let (width, c) = mark.look();
                for s in pieces {
                    ribbon_of(s, DVec2::ZERO, width, [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, 0.85], &mut x.overlay);
                }
            }
        }
        if let Some((k, id)) = self.line_tool.under {
            let color = if self.line_tool.what == What::Erase { [0.95, 0.25, 0.2, 0.85] } else { [0.35, 0.85, 0.45, 0.85] };
            for s in self.whole_road(k, id) {
                let Sel::Spline(k, id) = s else { continue };
                let Some(s) = doc.spline(k, id) else { continue };
                ribbon_of(s, tile_origin(k), w * 2.0, color, &mut x.overlay);
            }
        }
        if let Some(a) = self.line_tool.from {
            disc(&mut x.overlay, cam, a.pos + DVec3::Z * 0.1, w * 0.8, GREEN);
        }
        // the lanes' edges at the roads' ends near the cursor: where the lines of a junction start
        if !self.line_tool.what.two_clicks() || self.line_tool.what == What::Road {
            return;
        }
        let Some(p) = self.cursor.map(|c| c.truncate()) else { return };
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            for s in t.tile.splines.iter().filter(|s| !s.deleted && (s.prev_id == 0 || s.next_id == 0)) {
                if !roads::can_reach(org + DVec2::new(s.pos[0], s.pos[1]), s.length, p, 30.0) {
                    continue;
                }
                let Some(m) = assets.spline(&s.file).filter(|m| m.joinable() && !m.is_track()) else { continue };
                let c = omsi_geometry::SplineCurve::from_map(s, org).with_sli(&m.def);
                for (at, free) in [(0.0, s.prev_id == 0), (s.length, s.next_id == 0)] {
                    if !free || (c.point_at(at).truncate() - p).length() > 30.0 {
                        continue;
                    }
                    for e in edges(&m, s.mirror) {
                        disc(&mut x.overlay, cam, c.offset_point(at, e.x, surface(&m, s.mirror, e.x) + 0.1), w * 0.6, WHITE);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_spline, flat_map};

    const K: TileKey = (0, 0);
    /// A street 8 m wide, a lane each way, its asphalt 10 cm over its line.
    const STREET: &str = "[texture]\r\na.bmp\r\n\r\n[profile]\r\n0\r\n[profilepnt]\r\n-4\r\n0.1\r\n0\r\n0.1\r\n[profilepnt]\r\n4\r\n0.1\r\n1\r\n0.1\r\n\r\n[path]\r\n0\r\n-1.75\r\n0.1\r\n3.15\r\n1\r\n\r\n[path]\r\n0\r\n1.75\r\n0.1\r\n3.15\r\n0\r\n";

    /// A road going north from (100, 50), 40 m straight and then a bend to the right of radius
    /// 60, and another from (100, 20) south.
    fn world(name: &str) -> (Editor, Assets, Library) {
        let roots = crate::doc::tests::scratch(name);
        std::fs::create_dir_all(roots.content.join("Splines")).unwrap();
        std::fs::write(roots.content.join("Splines").join("road.sli"), STREET).unwrap();
        let mut assets = Assets::new(roots.omsi.clone(), roots.content.clone());
        assets.spline_wait("Splines\\road.sli", 5000).expect("it loads");
        let mut doc = flat_map(1);
        add_spline(&mut doc, K, 1, 100.0, 50.0, 0.0, 40.0, 0, 2);
        add_spline(&mut doc, K, 2, 100.0, 90.0, 0.0, 30.0, 1, 0);
        doc.tiles.get_mut(&K).unwrap().tile.splines[1].radius = 60.0;
        add_spline(&mut doc, K, 3, 110.0, 20.0, 180.0, 15.0, 0, 0);
        let mut ed = Editor::default();
        ed.open(doc);
        ed.content_dir = Some(roots.content.clone());
        ed.set_tool(Tool::Roads);
        ed.set_line_tool(true);
        (ed, assets, Library::default())
    }

    fn click(ed: &mut Editor, a: &mut Assets, lib: &Library, x: f64, y: f64) {
        ed.hover_point(a, lib, DVec3::new(x, y, 0.0));
        ed.left_press(a, lib, false);
    }

    fn marks(ed: &Editor) -> Vec<MapSpline> {
        ed.doc.as_ref().unwrap().tiles[&K].tile.splines.iter().filter(|s| !s.deleted && is_mark(&s.file)).cloned().collect()
    }

    #[test]
    fn a_line_follows_the_edge_it_starts_on_round_the_bend() {
        let (mut ed, mut a, lib) = world("lines-along");
        // (30 cm beside the middle: pulled onto it, and yellow there)
        click(&mut ed, &mut a, &lib, 100.3, 70.0);
        assert!(marks(&ed).is_empty() && ed.line_started());
        click(&mut ed, &mut a, &lib, 101.7, 104.0);
        let m = marks(&ed);
        assert_eq!(m.len(), 2, "a piece over each of the road's");
        assert!(m.iter().all(|s| s.file.contains("solid") && s.file.contains("e8be3c")), "{}", m[0].file);
        assert!((m[0].pos[0] - 100.0).abs() < 1e-6 && (m[0].pos[1] - 70.0).abs() < 0.1 && (m[0].pos[2] - 0.112).abs() < 1e-6, "{:?}", m[0].pos);
        assert!((m[1].radius - 60.0).abs() < 1e-6 && m[0].next_id == m[1].id && m[1].prev_id == m[0].id);
        ed.undo();
        assert!(marks(&ed).is_empty());
        // along the right edge: white, its bend tighter by what it lies to the right
        click(&mut ed, &mut a, &lib, 103.4, 70.0);
        click(&mut ed, &mut a, &lib, 104.7, 104.0);
        let m = marks(&ed);
        assert!(m.len() == 2 && m[0].file.contains("ebebe6") && (m[1].radius - 56.5).abs() < 1e-6, "{:?}", m.iter().map(|s| s.radius).collect::<Vec<_>>());
        // (the roads are as they were: no junction, no cut)
        assert_eq!(ed.doc.as_ref().unwrap().spline(K, 1).unwrap().length, 40.0);
    }

    #[test]
    fn a_line_from_one_road_to_another_arrives_as_each_runs() {
        let (mut ed, mut a, lib) = world("lines-between");
        click(&mut ed, &mut a, &lib, 100.0, 50.2);
        click(&mut ed, &mut a, &lib, 110.0, 19.9);
        let m = marks(&ed);
        let c: Vec<_> = m.iter().map(|s| omsi_geometry::SplineCurve::from_map(s, DVec2::ZERO)).collect();
        assert!(c.iter().any(|c| (c.start.truncate() - DVec2::new(100.0, 50.0)).length() < 1e-6 && roads::signed_deg(c.heading_deg - 180.0).abs() < 1e-6));
        let end = c.iter().find(|c| (c.end_point().truncate() - DVec2::new(110.0, 20.0)).length() < 0.01).expect("it ends at the other road's end");
        assert!(roads::signed_deg(end.heading_at(end.length) - 180.0).abs() < 0.1);
    }

    #[test]
    fn a_whole_road_gets_a_yellow_middle_and_white_edges() {
        let (mut ed, mut a, lib) = world("lines-road");
        ed.line_tool.what = What::Road;
        click(&mut ed, &mut a, &lib, 101.0, 55.0);
        click(&mut ed, &mut a, &lib, 99.0, 85.0);
        let mut m = marks(&ed);
        m.sort_by(|a, b| a.pos[0].total_cmp(&b.pos[0]));
        assert_eq!(m.len(), 3);
        assert!((m[0].pos[0] - 96.65).abs() < 1e-6 && (m[1].pos[0] - 100.0).abs() < 1e-6 && (m[2].pos[0] - 103.35).abs() < 1e-6);
        assert!(m[1].file.contains("double") && m[1].file.contains("e8be3c") && m[0].file.contains("solid_ebebe6"));
        ed.undo();
        assert!(marks(&ed).is_empty(), "one undo for all of them");
    }

    #[test]
    fn a_stop_line_crosses_its_own_way_and_an_arrow_faces_its_traffic() {
        let (mut ed, mut a, lib) = world("lines-signs");
        ed.line_tool.what = What::Stop;
        click(&mut ed, &mut a, &lib, 101.5, 80.0);
        let m = marks(&ed);
        assert!(m.len() == 1 && (m[0].pos[0] - 100.1).abs() < 1e-6 && (m[0].length - 3.3).abs() < 1e-6 && (m[0].heading - 90.0).abs() < 1e-6, "{m:?}");
        ed.undo();
        ed.line_tool.what = What::Arrow;
        for (x, heading, foot) in [(102.0, 0.0, 67.5), (98.0, 180.0, 72.5)] {
            click(&mut ed, &mut a, &lib, x, 70.0);
            let m = marks(&ed);
            assert!(m.len() == 1 && roads::signed_deg(m[0].heading - heading).abs() < 1e-6 && (m[0].pos[1] - foot).abs() < 0.1 && (m[0].length - 5.0).abs() < 1e-6, "{m:?}");
            ed.undo();
        }
    }

    #[test]
    fn a_painted_line_is_erased_and_repainted() {
        let (mut ed, mut a, lib) = world("lines-erase");
        click(&mut ed, &mut a, &lib, 100.0, 60.0);
        click(&mut ed, &mut a, &lib, 100.5, 104.0);
        ed.line_tool.what = What::Dashed;
        ed.hover_point(&mut a, &lib, DVec3::new(100.1, 75.0, 0.0));
        ed.left_press(&mut a, &lib, true);
        let m = marks(&ed);
        assert!(m.len() == 2 && m.iter().all(|s| s.file.contains("dashed_e8be3c")), "both pieces, still yellow");
        ed.line_tool.what = What::Erase;
        click(&mut ed, &mut a, &lib, 100.1, 75.0);
        assert!(marks(&ed).is_empty());
        assert!(ed.doc.as_ref().unwrap().spline(K, 1).is_some(), "the road stays");
        ed.undo();
        assert_eq!(marks(&ed).len(), 2);
    }

    #[test]
    fn lanes_meet_half_way_and_a_mirrored_road_is_seen_the_other_way_round() {
        let (_, mut a, _) = world("lines-edges");
        let m = a.spline("Splines\\road.sli").unwrap();
        for mirror in [false, true] {
            let e = edges(&m, mirror);
            assert_eq!(e.iter().map(|e| (e.x * 100.0).round() as i32).collect::<Vec<_>>(), [-350, 0, 350]);
            assert_eq!(e.iter().map(|e| (e.middle, e.shared)).collect::<Vec<_>>(), [(false, false), (true, true), (false, false)]);
        }
        // (a strip between the two ways: a line on either side of it)
        let apart = [(-4.0, 1, 3.15), (4.0, 0, 3.15)];
        assert!(!beside(&apart, 0) && (sides(&apart, 0).1 + 2.25).abs() < 1e-9 && (sides(&apart, 1).0 - 2.25).abs() < 1e-9);
        assert!((surface(&m, false, 2.0) - 0.1).abs() < 1e-6);
    }
}
