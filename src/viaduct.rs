//! Viaducts: a road up in the air as something that holds it there. A deck with a fascia, an
//! underside and parapets, pillars under it that stand clear of whatever passes below, and a
//! ramp between walls where the road comes up from the ground.
//!
//! The concrete is part of a copy of the road type written into the content folder (the type
//! itself is never changed): a piece of a viaduct names that copy, so whatever moves, bends or
//! deletes the road does so with its deck. The pillars and the walls across open ends are
//! objects on rows of its own splines. All of it is plain OMSI files.

use std::path::{Path, PathBuf};

use glam::{DVec2, DVec3, Vec2, Vec3};
use omsi_geometry::SplineCurve;
use tramo_mesh::{Material, Mesh};

use crate::assets::{Assets, SplineModel};
use crate::doc::{tile_origin, Document, Sel, TileKey};
use crate::editor::Editor;
use crate::history::History;
use crate::i18n::tr;
use crate::install::Roots;
use crate::road_edges::{is_road, Edges};
use crate::roads::Seg;
use crate::rows::{self, RowParams, Step};
use crate::sli::{El, Pnt, Profile, Sli, Texture};

/// The picture of the concrete; a face drawn with it belongs to the viaduct, not to the road.
const TEXTURE: &str = "tramo_viaduct.dds";
const SPLINES: &str = "Splines\\";
const PLACE: &str = "Splines\\Tramo\\bridges\\";
const OBJECTS: &str = "Sceneryobjects\\Tramo\\bridges\\";

/// A parapet: how wide, and how high over the road's edge (m).
const PARAPET: (f64, f64) = (0.3, 0.9);
/// The deck: its edge (the fascia) and its middle (the box under it), below the road (m).
const FASCIA: f64 = 0.5;
pub const DEPTH: f64 = 1.2;
/// How deep a ramp's walls go under the road (m).
const WALLS: f64 = 5.0;
/// A road lower than this over the ground needs nothing (m); up to the second, walls.
const LOW: f64 = 0.35;
const HIGH: f64 = 3.5;
/// Free height a road that passes below needs (m).
pub const HEADROOM: f64 = 4.6;
/// Between two pillars (m).
const SPAN: f64 = 25.0;
/// How long a pillar may be: the shortest that reaches the ground is taken, what is too much
/// of it stands in the ground.
const LENGTHS: [u32; 3] = [12, 30, 70];
/// Between two places looked at along a road (m).
const STEP: f64 = 2.5;

fn strip_start<'a>(s: &'a str, start: &str) -> Option<&'a str> {
    s.get(..start.len()).filter(|p| p.eq_ignore_ascii_case(start)).map(|_| &s[start.len()..])
}

/// What of a viaduct a piece of road is: its deck or a ramp between walls, and on which sides
/// of its type (before the map mirrors it) a parapet stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Part {
    pub deck: bool,
    pub left: bool,
    pub right: bool,
}

impl Part {
    fn tail(self) -> String {
        format!("_{}_{}", if self.deck { "deck" } else { "ramp" }, ["n", "l", "r", "lr"][self.left as usize + 2 * self.right as usize])
    }

    /// The type of this part of `base`.
    fn of(self, base: &str) -> Option<String> {
        let base = base.replace('/', "\\");
        let below = strip_start(&base, SPLINES).filter(|b| !b.contains(".."))?;
        let stem = below.get(..below.len().checked_sub(4)?)?;
        Some(format!("{PLACE}{stem}{}.sli", self.tail()))
    }
}

/// The road type a viaduct's was made from, and which part of it `rel` is (None: no viaduct).
pub fn read(rel: &str) -> Option<(String, Part)> {
    let rel = rel.replace('/', "\\");
    let below = strip_start(&rel, PLACE)?;
    let stem = below.get(..below.len().checked_sub(4)?)?;
    let (rest, sides) = stem.rsplit_once('_')?;
    let (base, what) = rest.rsplit_once('_')?;
    let (left, right) = [("n", (false, false)), ("l", (true, false)), ("r", (false, true)), ("lr", (true, true))].iter().find(|s| s.0.eq_ignore_ascii_case(sides))?.1;
    let deck = match what.to_ascii_lowercase().as_str() {
        "deck" => true,
        "ramp" => false,
        _ => return None,
    };
    Some((format!("{SPLINES}{base}.sli"), Part { deck, left, right }))
}

/// The road type a viaduct's was made from.
pub fn base_of(rel: &str) -> Option<String> {
    read(rel).map(|r| r.0)
}

/// The road type itself: of a viaduct's or a covered one, the one it was made from.
pub(crate) fn plain(rel: &str) -> String {
    base_of(rel).or_else(|| crate::road_cover::base_of(rel)).unwrap_or_else(|| rel.to_string())
}

/// One of a viaduct's own objects: a pillar or an end wall.
pub fn is_object(rel: &str) -> bool {
    strip_start(&rel.replace('/', "\\"), OBJECTS).is_some()
}

pub fn is_end(rel: &str) -> bool {
    is_object(rel) && rel.to_ascii_lowercase().contains("_end")
}

/// The faces of a type that belong to its viaduct taken out of it: whatever asks how wide the
/// road is, where its kerbs lie or what it is paved with is told of the road alone.
pub fn take_out(def: &mut omsi_scenery::Spline) -> Vec<omsi_scenery::sli::SplineProfile> {
    let own = |i: usize| def.textures.get(i).is_some_and(|t| t.file.rsplit(['\\', '/']).next().is_some_and(|n| n.eq_ignore_ascii_case(TEXTURE)));
    if !(0..def.textures.len()).any(own) {
        return Vec::new();
    }
    let (out, road) = std::mem::take(&mut def.profiles).into_iter().partition(|p| own(p.texture));
    def.profiles = road;
    out
}

// ---- its shape

type P = (f64, f64);

/// The cross-section of a road: its edges, its lowest place and its faces (left, right point).
struct Section {
    left: P,
    right: P,
    low: f64,
    faces: Vec<(P, P)>,
}

impl Section {
    fn new(faces: Vec<(P, P)>) -> Option<Section> {
        let left = faces.iter().map(|f| f.0).min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)))?;
        let right = faces.iter().map(|f| f.1).max_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
        let low = faces.iter().flat_map(|f| [f.0 .1, f.1 .1]).fold(f64::MAX, f64::min);
        (right.0 - left.0 > 1.0).then_some(Section { left, right, low, faces })
    }

    fn of_sli(s: &Sli) -> Option<Section> {
        Section::new(up(s.profiles.iter().flat_map(|p| p.pts.windows(2).map(|w| ((w[0].x, w[0].h), (w[1].x, w[1].h))))))
    }

    fn of_model(m: &SplineModel) -> Option<Section> {
        Section::new(up(m.def.profiles.iter().flat_map(|p| p.points.windows(2).map(|w| ((w[0].x as f64, w[0].z as f64), (w[1].x as f64, w[1].z as f64))))))
    }

    fn width(&self) -> f64 {
        self.right.0 - self.left.0
    }

    fn middle(&self) -> f64 {
        (self.left.0 + self.right.0) / 2.0
    }

    /// The underside from the left to the right outer edge, and those edges.
    fn bottom(&self, part: Part) -> Vec<P> {
        // (1 cm in from the road's own edge: nearer, OMSI takes it for a part of its surface)
        let l = self.left.0 + if part.left { -PARAPET.0 } else { 0.012 };
        let r = self.right.0 + if part.right { PARAPET.0 } else { -0.012 };
        if !part.deck {
            return vec![(l, self.low - WALLS), (r, self.low - WALLS)];
        }
        let quarter = self.width() / 4.0;
        vec![(l, self.low - FASCIA), (self.left.0 + quarter, self.low - DEPTH), (self.right.0 - quarter, self.low - DEPTH), (r, self.low - FASCIA)]
    }

    /// The concrete round the road, each face by its two points so that it looks out (a
    /// profile looks up where its points run from left to right).
    fn concrete(&self, part: Part) -> Vec<(P, P)> {
        let bottom = self.bottom(part);
        let (first, last) = (bottom[0], bottom[bottom.len() - 1]);
        let mut v: Vec<(P, P)> = Vec::new();
        let (l, r) = (self.left, self.right);
        if part.right {
            let top = r.1 + PARAPET.1;
            v.extend([((r.0, r.1 - 0.05), (r.0, top)), ((r.0, top), (last.0, top)), ((last.0, top), last)]);
        } else {
            v.push(((last.0, r.1), last));
        }
        if part.deck {
            v.extend(bottom.windows(2).rev().map(|w| (w[1], w[0])));
        }
        if part.left {
            let top = l.1 + PARAPET.1;
            v.extend([(first, (first.0, top)), ((first.0, top), (l.0, top)), ((l.0, top), (l.0, l.1 - 0.05))]);
        } else {
            v.push((first, (first.0, l.1)));
        }
        v
    }

    /// The wall across an end: the whole cross-section, seen from both ways along the road.
    fn end(&self, part: Part, mirror: bool) -> Mesh {
        let bottom = self.bottom(part);
        let under = |x: f64| {
            let w = bottom.windows(2).find(|w| x <= w[1].0).unwrap_or(&bottom[bottom.len() - 2..]);
            let t = ((x - w[0].0) / (w[1].0 - w[0].0).max(1e-6)).clamp(0.0, 1.0);
            w[0].1 + (w[1].1 - w[0].1) * t
        };
        let mut tops: Vec<(P, P)> = self.faces.clone();
        if part.left {
            tops.push(((self.left.0 - PARAPET.0, self.left.1 + PARAPET.1), (self.left.0, self.left.1 + PARAPET.1)));
        }
        if part.right {
            tops.push(((self.right.0, self.right.1 + PARAPET.1), (self.right.0 + PARAPET.0, self.right.1 + PARAPET.1)));
        }
        let mut m = Mesh::default();
        for (a, b) in tops {
            // (cut where the underside bends)
            let mut xs = vec![a.0, b.0];
            xs.extend(bottom.iter().map(|p| p.0).filter(|x| *x > a.0 + 1e-3 && *x < b.0 - 1e-3));
            xs.sort_by(f64::total_cmp);
            for w in xs.windows(2) {
                let h = |x: f64| a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0).max(1e-6) - 0.005;
                let quad = [(w[0], h(w[0])), (w[1], h(w[1])), (w[1], under(w[1])), (w[0], under(w[0]))];
                for back in [false, true] {
                    let mut pts = quad.map(|p| (if mirror { -p.0 } else { p.0 }, p.1));
                    if back {
                        pts.reverse();
                    }
                    let verts = pts.iter().map(|p| m.add_vertex(Vec3::new(p.0 as f32, 0.0, p.1 as f32))).collect();
                    let uvs = pts.iter().map(|p| Vec2::new((p.0 * TILE) as f32, (-p.1 * TILE) as f32)).collect();
                    m.add_face(verts, uvs, 0);
                }
            }
        }
        m
    }

    /// Where the shafts of a pillar stand beside its middle, and half the width of one.
    fn shafts(&self) -> (Vec<f64>, f64) {
        let w = self.width();
        let side = w / 4.0 - 0.3;
        match w {
            w if w < 12.0 => (vec![0.0], (w * 0.12).clamp(0.5, 1.2)),
            w if w < 22.0 => (vec![-side, side], 0.6),
            _ => (vec![-side, 0.0, side], 0.7),
        }
    }

    /// A pillar `length` m long under the deck: its shafts and the beam they carry (`whole`),
    /// or its shafts alone, for what runs into it.
    fn pillar(&self, length: f64, whole: bool) -> Mesh {
        // (a little into the deck: that may climb or lean over the beam)
        let top = self.low - DEPTH + 0.15;
        let beam = 1.0;
        let (at, half) = self.shafts();
        let mut m = Mesh::default();
        if whole {
            let reach = self.width() / 4.0;
            let foot = at.iter().fold(0.0f64, |a, x| a.max(x.abs())) + half;
            prism(&mut m, [(-reach, -0.65), (reach, -0.65), (reach, 0.65), (-reach, 0.65)].to_vec(), [(-foot, -0.65), (foot, -0.65), (foot, 0.65), (-foot, 0.65)].to_vec(), top, top - beam);
        }
        for x in at {
            let (h, d, c) = (half, 0.55, 0.15);
            let ring: Vec<P> = [(h - c, -d), (h, -d + c), (h, d - c), (h - c, d), (-h + c, d), (-h, d - c), (-h, -d + c), (-h + c, -d)].iter().map(|p| (x + p.0, p.1)).collect();
            prism(&mut m, ring.clone(), ring, top - beam + 0.05, top - length);
        }
        m
    }
}

/// How many pictures of the concrete go on a metre.
const TILE: f64 = 0.25;

/// Faces that look up (as `Edges::of` takes them).
fn up(faces: impl Iterator<Item = (P, P)>) -> Vec<(P, P)> {
    faces.filter(|(a, b)| b.0 - a.0 > 1e-4 && [a.1, b.1].iter().all(|h| (-8.0..2.0).contains(h))).collect()
}

/// A body between two outlines (counter-clockwise seen from above) at heights `z1` over `z0`.
fn prism(m: &mut Mesh, top: Vec<P>, foot: Vec<P>, z1: f64, z0: f64) {
    let n = top.len();
    let v = |p: P, z: f64| Vec3::new(p.0 as f32, p.1 as f32, z as f32);
    let mut along = 0.0;
    for i in 0..n {
        let j = (i + 1) % n;
        let wide = (top[j].0 - top[i].0).hypot(top[j].1 - top[i].1);
        let pts = [v(foot[i], z0), v(foot[j], z0), v(top[j], z1), v(top[i], z1)];
        let us = [along, along + wide, along + wide, along];
        along += wide;
        let verts = pts.iter().map(|p| m.add_vertex(*p)).collect();
        let uvs = pts.iter().zip(us).map(|(p, u)| Vec2::new((u * TILE) as f32, -p.z * TILE as f32)).collect();
        m.add_face(verts, uvs, 0);
    }
    for (ring, z, over) in [(&top, z1, true), (&foot, z0, false)] {
        let mut pts: Vec<Vec3> = ring.iter().map(|p| v(*p, z)).collect();
        if !over {
            pts.reverse();
        }
        let verts = pts.iter().map(|p| m.add_vertex(*p)).collect();
        m.add_face(verts, pts.iter().map(|p| Vec2::new(p.x, p.y) * TILE as f32).collect(), 0);
    }
}

// ---- its files

/// An object of the viaduct type made from `base`: `what` "pillar12", "deck_lr_end", …
fn object_of(base: &str, what: &str) -> Option<String> {
    let base = base.replace('/', "\\");
    let below = strip_start(&base, SPLINES).filter(|b| !b.contains(".."))?;
    Some(format!("{OBJECTS}{}_{what}.sco", below.get(..below.len().checked_sub(4)?)?))
}

fn end_of(base: &str, part: Part, mirror: bool) -> Option<String> {
    object_of(base, &format!("{}_end{}", &part.tail()[1..], if mirror { "_m" } else { "" }))
}

/// The folder of a file in the content folder, made with the folders under it in `with`.
fn place(roots: &Roots, rel: &str, with: &str) -> anyhow::Result<(PathBuf, PathBuf)> {
    let p = omsi_cfg::resolve_path(&roots.content, rel);
    let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
    let tex = dir.join("texture");
    std::fs::create_dir_all(&tex)?;
    std::fs::create_dir_all(dir.join(with))?;
    let picture = tex.join(TEXTURE);
    if !picture.is_file() {
        std::fs::write(picture, crate::import3d::textures::dds_dxt(&crate::construct::Finish::Concrete.picture(), 0))?;
    }
    Ok((p, dir))
}

fn write_text(path: &Path, text: &str) -> std::io::Result<()> {
    crate::doc::safe::write_atomic(path, &omsi_cfg::encode_text(&text.replace('\n', "\r\n")))
}

fn write_object(roots: &Roots, rel: &str, mesh: &Mesh, hit: Option<&Mesh>) -> anyhow::Result<()> {
    let (sco, dir) = place(roots, rel, "model")?;
    let stem = sco.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let look = [Material { texture: Some(TEXTURE.into()), ..Default::default() }];
    write_text(&dir.join("model").join(format!("{stem}.x")), &tramo_mesh::export::to_x(mesh, &look).0)?;
    let solid = match hit {
        Some(h) => {
            write_text(&dir.join("model").join(format!("{stem}_hit.x")), &tramo_mesh::export::to_x(h, &look).0)?;
            format!("[collision_mesh]\n{stem}_hit.x\n\n[fixed]\n\n")
        }
        None => "[nocollision]\n\n".into(),
    };
    Ok(write_text(&sco, &format!("File created with Tramo\n\n[friendlyname]\n{stem}\n\n[groups]\n2\nTramo\nBridges\n\n[mesh]\n{stem}.x\n\n{solid}"))?)
}

/// Write these parts of the viaduct type made from `base`, with the walls for their ends and
/// the pillars, into the content folder.
fn write(roots: &Roots, base: &str, parts: &[Part]) -> anyhow::Result<()> {
    let none = || anyhow::anyhow!("{} {base}", tr("No viaduct can be made of this type:"));
    let from = [&roots.content, &roots.omsi].iter().map(|r| omsi_cfg::resolve_path(r, base)).find(|p| p.is_file()).ok_or_else(none)?;
    let road = Sli::from_bytes(&std::fs::read(&from)?);
    let sec = Section::of_sli(&road).ok_or_else(none)?;
    let names: Vec<String> = road.textures.iter().map(|t| t.file.clone()).collect();
    for part in parts {
        let (path, dir) = place(roots, &part.of(base).ok_or_else(none)?, "texture")?;
        crate::lanes_edit::bring_textures(roots, &from, &names, &dir.join("texture"))?;
        let mut s = road.clone();
        // (a picture named by a path from the type's own folder now lies beside its copy)
        for t in s.textures.iter_mut().filter(|t| t.file.contains(['\\', '/'])) {
            t.file = t.name().to_string();
        }
        s.textures.push(El::new(Texture::new(TEXTURE)));
        let tex = s.textures.len() - 1;
        let mut u = 0.0;
        for (i, (a, b)) in sec.concrete(*part).into_iter().enumerate() {
            let next = u + (b.0 - a.0).hypot(b.1 - a.1) * TILE;
            let pnt = |p: P, u: f64| Pnt { x: p.0, h: p.1, u, v: TILE };
            let face = Profile { tex, pts: vec![pnt(a, u), pnt(b, next)] };
            s.profiles.push(if i == 0 { El::noted(face, "Viaduct:") } else { El::new(face) });
            u = next;
        }
        crate::doc::safe::write_atomic(&path, &s.to_bytes())?;
        for mirror in [false, true] {
            write_object(roots, &end_of(base, *part, mirror).ok_or_else(none)?, &sec.end(*part, mirror), None)?;
        }
    }
    if parts.iter().any(|p| p.deck) {
        for l in LENGTHS {
            write_object(roots, &object_of(base, &format!("pillar{l}")).ok_or_else(none)?, &sec.pillar(l as f64, true), Some(&sec.pillar(l as f64, false)))?;
        }
    }
    crate::hot::own_change();
    Ok(())
}

// ---- what lies round it

/// The roads, tracks and junction plates of a map as places every 2 m, in 20 m cells.
pub struct Around {
    cells: std::collections::HashMap<(i64, i64), Vec<Spot>>,
}

#[derive(Clone, Copy)]
struct Spot {
    at: DVec3,
    /// Right of the way the road or the lane runs.
    side: DVec2,
    left: f64,
    right: f64,
    id: i64,
}

const CELL: f64 = 20.0;

impl Around {
    /// [`Around::seen`], waiting for the types not read yet: a road or a junction just made
    /// must not be taken for none.
    fn new(doc: &Document, assets: &mut Assets, (lo, hi): (DVec2, DVec2), reach: f64, but: &[i64]) -> Around {
        let (mut objects, mut splines) = (std::collections::HashSet::new(), std::collections::HashSet::new());
        let size = crate::doc::tile_size();
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            let near = |p: [f64; 3], r: f64| (org + DVec2::new(p[0], p[1])).cmpge(lo - r).all() && (org + DVec2::new(p[0], p[1])).cmple(hi + r).all();
            if near([size / 2.0, size / 2.0, 0.0], reach + size * 1.5) {
                objects.extend(t.tile.objects.iter().filter(|o| near(o.pos, reach + 60.0)).map(|o| o.file.to_lowercase()));
                splines.extend(t.tile.splines.iter().filter(|s| !s.deleted && near(s.pos, reach + s.length)).map(|s| s.file.to_lowercase()));
            }
        }
        assets.load_models(&objects, &splines, 8000);
        Self::seen(doc, assets, (lo, hi), reach, but)
    }

    /// Everything within `reach` m of the box `lo`..`hi`, but the splines `but`, of the types
    /// that are read.
    fn seen(doc: &Document, assets: &mut Assets, (lo, hi): (DVec2, DVec2), reach: f64, but: &[i64]) -> Around {
        let mut cells: std::collections::HashMap<(i64, i64), Vec<Spot>> = Default::default();
        let mut add = |s: Spot| cells.entry(cell(s.at.truncate())).or_default().push(s);
        let (lo, hi) = (lo - DVec2::splat(reach), hi + DVec2::splat(reach));
        let near = |p: DVec2, r: f64| p.x + r > lo.x && p.x - r < hi.x && p.y + r > lo.y && p.y - r < hi.y;
        let size = crate::doc::tile_size();
        for (k, t) in &doc.tiles {
            let org = tile_origin(*k);
            if !near(org + DVec2::splat(size / 2.0), size * 1.5) {
                continue;
            }
            for s in t.tile.splines.iter().filter(|s| !s.deleted && s.length > 1e-3 && !but.contains(&s.id)) {
                if !near(org + DVec2::new(s.pos[0], s.pos[1]), s.length) {
                    continue;
                }
                let Some(e) = assets.spline(&s.file).filter(|m| is_road(m) || m.is_track()).and_then(|m| Edges::of(&m)) else { continue };
                let (left, right) = if s.mirror { (-e.right.0, -e.left.0) } else { (e.left.0, e.right.0) };
                let c = SplineCurve::from_map(s, org);
                let n = (s.length / 2.0).ceil().max(1.0) as usize;
                for i in 0..=n {
                    let at = s.length * i as f64 / n as f64;
                    add(Spot { at: c.point_at(at), side: crate::roads::right(c.heading_at(at)), left, right, id: s.id });
                }
            }
            for o in &t.tile.objects {
                let at = org + DVec2::new(o.pos[0], o.pos[1]);
                if !near(at, 60.0) {
                    continue;
                }
                let Some(m) = assets.object(&o.file).filter(|m| m.paths.iter().any(|p| p.kind != 1)) else { continue };
                // (by its lanes: a junction has islands and corners to stand on)
                let pose = crate::place::Pose::of_object(doc.object_world(*k, o, m.abs_height), o.rot);
                for p in m.paths.iter().filter(|p| p.kind != 1) {
                    let c = crate::lanes::object_path_curve(p);
                    let n = ((c.length / 2.0).ceil().max(1.0) as usize).min(200);
                    let at = |s: f64| crate::object_paths::world_point(&c, s, &pose, m.deform.as_deref());
                    let half = p.width as f64 / 2.0 + 0.5;
                    for i in 0..=n {
                        let s = c.length * i as f64 / n as f64;
                        let way = (at((s + 0.1).min(c.length)) - at((s - 0.1).max(0.0))).truncate().normalize_or_zero();
                        add(Spot { at: at(s), side: DVec2::new(way.y, -way.x), left: -half, right: half, id: 0 });
                    }
                }
            }
        }
        Around { cells }
    }

    /// The heights of what passes over or comes within `free` m of `p`.
    pub fn at(&self, p: DVec2, free: f64) -> impl Iterator<Item = (f64, i64)> + '_ {
        let (x, y) = cell(p);
        // (a wide road's line may lie two cells away)
        (x - 2..=x + 2).flat_map(move |x| (y - 2..=y + 2).map(move |y| (x, y))).filter_map(|c| self.cells.get(&c)).flatten().filter_map(move |s| {
            let d = p - s.at.truncate();
            let (across, along) = (d.dot(s.side), d.perp_dot(s.side).abs());
            let hit = along <= 1.05 + free && across > s.left - free && across < s.right + free;
            hit.then_some((s.at.z, s.id))
        })
    }
}

fn cell(p: DVec2) -> (i64, i64) {
    ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64)
}

fn box_of(points: impl Iterator<Item = DVec2>) -> (DVec2, DVec2) {
    points.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

// ---- how a drawn one climbs

/// The heights of a viaduct drawn in one go.
#[derive(Debug, Clone)]
pub struct Climb {
    /// Its pieces, and the height and grade (%) at each of their joints.
    pub pieces: Vec<Seg>,
    pub joints: Vec<(f64, f64)>,
    /// The steepest grade (%), and how high over the ground it gets.
    pub steepest: f64,
    pub top: f64,
    /// Something it crosses, or its own height, would need a longer ramp.
    pub short: bool,
}

/// What a viaduct is drawn by: how high over the ground, whether it comes down at its end
/// (else it ends up there, to be drawn on), and a height its end must have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wish {
    pub height: f64,
    pub down: bool,
    pub end: Option<f64>,
}

/// A viaduct along `segs` from height `z0`: up at 6 % (up to 10 % where there is no room for
/// less), level over what it crosses (`over`: where along it, and how high it has to be), and
/// down again.
pub fn climb(segs: &[Seg], z0: f64, wish: Wish, ground: &dyn Fn(DVec2) -> f64, over: &[(f64, f64)]) -> Option<Climb> {
    let total = crate::roads::total_length(segs);
    if total < 10.0 {
        return None;
    }
    let pieces = crate::roads::split(segs, 20.0);
    let curves: Vec<SplineCurve> = segs.iter().map(|s| s.curve()).collect();
    let point = |at: f64| {
        let mut at = at.clamp(0.0, total);
        for c in &curves {
            if at <= c.length {
                return c.point_at(at).truncate();
            }
            at -= c.length;
        }
        curves.last().map(|c| c.end_point().truncate()).unwrap_or_default()
    };
    let n = (total / STEP).ceil() as usize;
    let places: Vec<(f64, f64)> = (0..=n).map(|i| total * i as f64 / n as f64).map(|s| (s, ground(point(s)))).collect();
    // the height it is to have over the straight line from ground to ground: the one asked
    // for, more where a hill or a road under it needs it
    let (g0, g1) = (places[0].1.min(z0), places[n].1);
    let line = |s: f64| g0 + (g1 - g0) * s / total;
    let hill = places.iter().filter(|p| p.0 > total * 0.25 && p.0 < total * 0.75).map(|p| p.1 - line(p.0)).fold(0.0, f64::max);
    let lift = over.iter().map(|o| o.1 - line(o.0)).fold(wish.height + hill, f64::max);
    let deck = |s: f64| line(s) + lift;
    let end = wish.end.or(wish.down.then_some(g1));
    // (the grade changes over this far, half of it before and half behind)
    let soft = 12.0f64.min(total / 4.0);
    let raw = |s: f64, grade: f64| {
        let (a, b) = ((s - soft / 2.0).max(0.0) * grade, (total - s - soft / 2.0).max(0.0) * grade);
        let (mut lo, mut hi) = (z0 - a, z0 + a);
        if let Some(e) = end {
            (lo, hi) = (lo.max(e - b), hi.min(e + b));
        }
        if lo <= hi { Some(deck(s).clamp(lo, hi)) } else { None }
    };
    let fits = |grade: f64| {
        let need = |s: f64, z: f64| raw(s, grade).is_some_and(|v| v >= z - 0.05);
        let level = (0..=n).any(|i| need(places[i].0, deck(places[i].0)));
        places.iter().all(|p| raw(p.0, grade).is_some()) && level && over.iter().all(|o| need(o.0, o.1))
    };
    let found = [0.06, 0.08, 0.1].into_iter().find(|g| fits(*g));
    let grade = found.unwrap_or(0.1);
    // (too near for that: as steep as it takes)
    let even = |s: f64| z0 + (end.unwrap_or(z0) - z0) * s / total;
    let bare = |s: f64| match () {
        _ if s <= 0.0 => z0,
        // (left up there it goes on as it runs)
        _ if s >= total && end.is_some() => end.unwrap_or(z0),
        _ => raw(s, grade).unwrap_or_else(|| even(s)),
    };
    let z = |s: f64| (0..=24).map(|i| bare(s + soft * (i as f64 / 24.0 - 0.5))).sum::<f64>() / 25.0;
    let mut joints = vec![];
    let mut at = 0.0;
    for i in 0..=pieces.len() {
        joints.push((z(at), (z(at + 0.5) - z(at - 0.5)) * 100.0));
        at += pieces.get(i).map_or(0.0, |p| p.length);
    }
    // the curve as it will be laid, for what is told of it
    let steepest = (0..n).map(|i| (z(places[i + 1].0) - z(places[i].0)) / (places[i + 1].0 - places[i].0) * 100.0).fold(0.0f64, |a, g| a.max(g.abs()));
    let top = places.iter().map(|p| z(p.0) - p.1).fold(0.0, f64::max);
    Some(Climb { pieces, joints, steepest, top, short: found.is_none() })
}

// ---- building it

/// A place along a chain of roads: which of them, how far along it, and what it is to be.
#[derive(Clone, Copy)]
struct Place {
    step: usize,
    local: f64,
    what: What,
    /// Something passes below: it stays a deck, however short.
    held: bool,
    left: bool,
    right: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum What {
    Plain,
    Ramp,
    Deck,
}

/// A piece of road as it came out: its spline and what it is.
pub(crate) type Piece = (TileKey, i64, f64, Option<Part>);

impl Editor {
    /// The selected roads (and tracks) made viaducts where they are up in the air, or taken
    /// back to plain roads; one undo step. How many roads.
    pub fn viaduct_selected(&mut self, assets: &mut Assets, on: bool) -> usize {
        let ids: Vec<(TileKey, i64)> = self.selection().iter().filter_map(|s| if let Sel::Spline(k, id) = s { Some((*k, *id)) } else { None }).collect();
        if ids.is_empty() {
            return 0;
        }
        self.history.begin(if on { tr("Build a viaduct") } else { tr("Take the viaduct away") });
        match self.viaduct_along(assets, &ids, on, true) {
            Ok(made) => {
                self.history.commit();
                let n = made.iter().filter(|p| p.3.is_some()).count();
                if on && n == 0 {
                    self.toast(tr("No selected road is above the ground: raise it first, or draw it with Viaduct on"));
                } else if on {
                    self.toast(format!("{} {}", tr("Viaduct built. Pillars:"), pillars_on(self.doc.as_ref(), &made)));
                }
                self.set_selection(made.iter().map(|p| Sel::Spline(p.0, p.1)).collect());
                ids.len()
            }
            Err(e) => {
                if let Some(doc) = self.doc.as_mut() {
                    self.history.rollback(doc);
                }
                self.error(format!("{e}"));
                0
            }
        }
    }

    /// The streets a generated town has lifted over others made viaducts, piece by piece as
    /// they were laid. Inside an open history step. How many pieces.
    pub(crate) fn viaducts_for(&mut self, assets: &mut Assets, ids: &[(TileKey, i64)]) -> anyhow::Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        Ok(self.viaduct_along(assets, ids, true, false)?.iter().filter(|p| p.3.is_some()).count())
    }

    /// Make the roads `ids` viaducts where they are up in the air (`on`), or plain roads. Inside an
    /// open history step. Each is cut where it changes (`cut`), or is one thing from end to
    /// end. The pieces they are now.
    pub(crate) fn viaduct_along(&mut self, assets: &mut Assets, ids: &[(TileKey, i64)], on: bool, cut: bool) -> anyhow::Result<Vec<Piece>> {
        let Some(doc) = self.doc.as_mut() else { return Ok(Vec::new()) };
        let hist = &mut self.history;
        // (the pieces, and the tiles of what they are linked to: a cut links anew)
        let ids: Vec<(TileKey, i64)> = ids.iter().copied().filter(|(k, id)| doc.spline(*k, *id).is_some_and(|s| s.length > 1e-3)).collect();
        for id in crate::road_cover::with_linked(doc, &ids.iter().map(|i| i.1).collect::<Vec<_>>()) {
            if let Some((k, _)) = doc.find_spline(id) {
                hist.touch_tile(doc, k);
            }
        }
        hist.touch_global(doc);
        // what it had is taken off first
        for (k, id) in &ids {
            let old: Vec<usize> = rows::rows_on(doc, *k, *id).into_iter().filter(|i| is_object(&doc.tiles[k].tile.spline_attachments[*i].file)).collect();
            old.into_iter().rev().for_each(|i| rows::remove(doc, *k, i));
            if let Some(base) = doc.spline(*k, *id).and_then(|s| base_of(&s.file)) {
                set_file(doc, *k, *id, &base);
            }
        }
        if !on {
            let all = crate::road_cover::with_linked(doc, &ids.iter().map(|i| i.1).collect::<Vec<_>>());
            crate::road_cover::recap(doc, hist, &all);
            return Ok(ids.iter().filter_map(|(k, id)| Some((*k, *id, doc.spline(*k, *id)?.length, None))).collect());
        }
        let sels: Vec<Sel> = ids.iter().map(|i| Sel::Spline(i.0, i.1)).collect();
        let chains = rows::chains(doc, &sels);
        let mut out = Vec::new();
        let mut bridged = Vec::new();
        for chain in chains {
            let (pieces, built) = build_chain(doc, assets, &chain, cut)?;
            bridged.extend(built);
            out.extend(pieces);
        }
        let all = crate::road_cover::with_linked(doc, &out.iter().map(|i| i.1).collect::<Vec<_>>());
        crate::road_cover::recap(doc, hist, &all);
        for (pieces, sections) in bridged {
            set_pillars(doc, assets, &pieces, &sections);
        }
        assets.forget_failed();
        Ok(out)
    }
}

/// How many pillars stand under these pieces.
pub(crate) fn pillars_on(doc: Option<&Document>, pieces: &[Piece]) -> usize {
    let Some(doc) = doc else { return 0 };
    let on = |p: &Piece| rows::rows_on(doc, p.0, p.1).into_iter().map(|i| &doc.tiles[&p.0].tile.spline_attachments[i].file).filter(|f| is_object(f) && !is_end(f)).count();
    pieces.iter().map(on).sum()
}

fn set_file(doc: &mut Document, k: TileKey, id: i64, file: &str) {
    let Some(t) = doc.tiles.get_mut(&k) else { return };
    if let Some(s) = t.tile.splines.iter_mut().find(|s| s.id == id && !s.deleted) {
        s.file = file.to_string();
    }
    t.touch_content();
}

/// The pieces of a chain, each with whether the chain runs against it, and their types'
/// cross-sections.
type Built = (Vec<(Piece, bool)>, std::collections::HashMap<String, Section>);

/// One chain of roads, cut where it changes from plain to ramp to deck, each piece given its
/// type. The pieces in the order of the chain, and the stretches that need pillars.
fn build_chain(doc: &mut Document, assets: &mut Assets, chain: &[Step], cut: bool) -> anyhow::Result<(Vec<Piece>, Option<Built>)> {
    let mut sections: std::collections::HashMap<String, Section> = Default::default();
    let untouched = |doc: &Document| chain.iter().filter_map(|s| Some((s.key, s.id, doc.spline(s.key, s.id)?.length, None))).collect::<Vec<Piece>>();
    for st in chain {
        let Some(base) = doc.spline(st.key, st.id).map(|s| plain(&s.file)) else { return Ok((untouched(doc), None)) };
        let key = base.to_lowercase();
        if sections.contains_key(&key) {
            continue;
        }
        let Some(m) = assets.spline_wait(&base, 4000) else { anyhow::bail!("{}", tr("The models are not loaded yet")) };
        // (a footway, a river, a wall: nothing to carry)
        let Some(sec) = Some(&m).filter(|m| is_road(m) || m.is_track()).and_then(|m| Section::of_model(m)) else { return Ok((untouched(doc), None)) };
        sections.insert(key, sec);
    }
    let curves: Vec<(SplineCurve, bool, String)> = chain.iter().filter_map(|st| {
        let s = doc.spline(st.key, st.id)?;
        Some((SplineCurve::from_map(s, tile_origin(st.key)), s.mirror, plain(&s.file)))
    }).collect();
    let own: Vec<i64> = chain.iter().map(|s| s.id).collect();
    let span = box_of(curves.iter().flat_map(|c| [0.0, 0.5, 1.0].map(|f| c.0.point_at(c.0.length * f).truncate())));
    let around = Around::new(doc, assets, span, chain.iter().map(|s| s.length).fold(0.0, f64::max) + 30.0, &own);
    // what each place along it is
    let mut places: Vec<Place> = Vec::new();
    for (i, st) in chain.iter().enumerate() {
        let (c, mirror, base) = &curves[i];
        let sec = &sections[&base.to_lowercase()];
        let sign = if *mirror { -1.0 } else { 1.0 };
        let n = (c.length / STEP).ceil().max(1.0) as usize;
        for j in 0..=n {
            let f = if st.reversed { n - j } else { j };
            let at = c.length * f as f64 / n as f64;
            let p = c.point_at(at);
            let side = crate::roads::right(c.heading_at(at));
            let across = |x: f64| p.truncate() + side * x * sign;
            let over = [sec.left.0, sec.middle(), sec.right.0].iter().filter_map(|x| Some(p.z + sec.low - doc.height_at(across(*x))? as f64)).fold(f64::MIN, f64::max);
            let below = [sec.left.0, sec.middle(), sec.right.0].iter().any(|x| around.at(across(*x), 2.0).any(|o| o.0 < p.z - 2.5));
            let beside = |x: f64| around.at(across(x), 0.1).any(|o| (o.0 - p.z).abs() < 1.0);
            let what = match over {
                _ if below => What::Deck,
                o if o > HIGH => What::Deck,
                o if o > LOW => What::Ramp,
                _ => What::Plain,
            };
            places.push(Place { step: i, local: at, what, held: below, left: !beside(sec.left.0 - 0.7), right: !beside(sec.right.0 + 0.7) });
        }
    }
    smooth(&mut places);
    clear_sides(&mut places);
    // the pieces: cut at each change, back to front so that what is before keeps its numbers
    let mut pieces: Vec<(Piece, bool)> = Vec::new();
    for (i, st) in chain.iter().enumerate() {
        let mut here: Vec<&Place> = places.iter().filter(|p| p.step == i).collect();
        here.sort_by(|a, b| a.local.total_cmp(&b.local));
        // (the lengths it is cut into, with what each is)
        let mut runs: Vec<(f64, What, bool, bool)> = Vec::new();
        for w in here.windows(2) {
            // (a stretch between two places is what the higher of them is; a parapet stands
            // where both have room for it)
            let what = if (w[0].what as u8) > (w[1].what as u8) { w[0].what } else { w[1].what };
            let r = (w[1].local, what, w[0].left && w[1].left, w[0].right && w[1].right);
            match runs.last_mut() {
                Some(l) if (l.1, l.2, l.3) == (r.1, r.2, r.3) || (r.1 == What::Plain && l.1 == What::Plain) => l.0 = r.0,
                _ => runs.push(r),
            }
        }
        if !cut && runs.len() > 1 {
            let most = runs.iter().map(|r| r.1).max_by_key(|w| *w as u8).unwrap_or(What::Plain);
            runs = vec![(runs[runs.len() - 1].0, most, runs.iter().all(|r| r.2), runs.iter().all(|r| r.3))];
        }
        let Some(base) = curves.get(i).map(|c| c.2.clone()) else { continue };
        let mut mine: Vec<Piece> = Vec::new();
        for (n, r) in runs.iter().enumerate().rev() {
            let from = if n > 0 { runs[n - 1].0 } else { 0.0 };
            let part = (r.1 != What::Plain).then_some(Part { deck: r.1 == What::Deck, left: r.2, right: r.3 });
            let id = if n == 0 { st.id } else { doc.split_spline(st.key, st.id, from).unwrap_or(st.id) };
            mine.push((st.key, id, r.0 - from, part));
        }
        if !st.reversed {
            mine.reverse();
        }
        for p in &mine {
            set_file(doc, p.0, p.1, &p.3.and_then(|part| part.of(&base)).unwrap_or_else(|| base.clone()));
        }
        pieces.extend(mine.into_iter().map(|p| (p, st.reversed)));
    }
    // the files of what it is made of
    let mut parts: std::collections::HashMap<String, (String, Vec<Part>)> = Default::default();
    for ((k, id, _, part), _) in &pieces {
        let (Some(part), Some(s)) = (part, doc.spline(*k, *id)) else { continue };
        let base = plain(&s.file);
        let e = parts.entry(base.to_lowercase()).or_insert((base, Vec::new()));
        if !e.1.contains(part) {
            e.1.push(*part);
        }
    }
    for (base, parts) in parts.values() {
        write(&assets.roots(), base, parts)?;
    }
    Ok((pieces.iter().map(|p| p.0).collect(), Some((pieces, sections))))
}

/// Runs too short to be a part of their own take what is beside them.
fn smooth(places: &mut [Place]) {
    let same = |places: &[Place], i: usize| places[i..].iter().take_while(|p| p.what == places[i].what).count();
    // (the shortest first would matter only for a saw of them: two goes settle what there is)
    for _ in 0..2 {
        let mut i = 0;
        while i < places.len() {
            let n = same(places, i);
            let (held, what) = (places[i..i + n].iter().any(|p| p.held), places[i].what);
            let sides: Vec<What> = [i.checked_sub(1), (i + n < places.len()).then_some(i + n)].into_iter().flatten().map(|j| places[j].what).collect();
            // (up, never down to the plain road: a deck's gap is filled, a low hump is walled)
            let to = match what {
                What::Deck => What::Ramp,
                _ if sides.len() == 2 => *sides.iter().min_by_key(|w| **w as u8).unwrap(),
                _ => what,
            };
            if n < 4 && !held && to != what && !(what == What::Deck && sides.is_empty()) && to != What::Plain {
                places[i..i + n].iter_mut().for_each(|p| p.what = to);
            }
            i += n;
        }
    }
}

/// A parapet ends a little before the road that comes in beside it, and none stands in a gap
/// between two such places.
fn clear_sides(places: &mut [Place]) {
    let sides: [fn(&mut Place) -> &mut bool; 2] = [|p| &mut p.left, |p| &mut p.right];
    for side in sides {
        let was: Vec<bool> = places.iter_mut().map(|p| *side(p)).collect();
        let open = |i: usize| !was[i];
        for i in 0..was.len() {
            let near = |r: std::ops::RangeInclusive<usize>| r.into_iter().any(|j| j < was.len() && open(j));
            if near(i.saturating_sub(1)..=i + 1) || near(i.saturating_sub(3)..=i) && near(i..=i + 3) {
                *side(&mut places[i]) = false;
            }
        }
    }
}

/// Pillars under the decks of these pieces (in the order of their chain), about every
/// [`SPAN`] m, each moved along where a road, a track or a junction passes below.
fn set_pillars(doc: &mut Document, assets: &mut Assets, pieces: &[(Piece, bool)], sections: &std::collections::HashMap<String, Section>) {
    let curves: Vec<Option<(SplineCurve, bool, String)>> = pieces.iter().map(|(p, _)| doc.spline(p.0, p.1).map(|s| (SplineCurve::from_map(s, tile_origin(p.0)), s.mirror, plain(&s.file)))).collect();
    let own: Vec<i64> = pieces.iter().map(|p| p.0 .1).collect();
    let span = box_of(curves.iter().flatten().flat_map(|c| [0.0, 0.5, 1.0].map(|f| c.0.point_at(c.0.length * f).truncate())));
    let around = Around::new(doc, assets, span, pieces.iter().map(|p| p.0 .2).fold(0.0, f64::max) + 30.0, &own);
    let mut i = 0;
    while i < pieces.len() {
        let n = pieces[i..].iter().take_while(|p| p.0 .3.is_some_and(|p| p.deck)).count();
        if n == 0 {
            i += 1;
            continue;
        }
        let run = &pieces[i..i + n];
        let total: f64 = run.iter().map(|p| p.0 .2).sum();
        let spans = (total / SPAN).ceil().max(1.0);
        // (one at an end that stops up there, and at one where another viaduct goes on that has
        // none near)
        let first = bare_end(doc, &run[0], true, &own).then_some(1.0);
        let last = bare_end(doc, &run[n - 1], false, &own).then_some(total - 1.0);
        let between = (1..spans as usize).map(|j| total * j as f64 / spans);
        for want in first.into_iter().chain(between).chain(last).collect::<Vec<f64>>() {
            // (the nearest place that is clear, up to just before the next one's own)
            let moved = (0..=(total / spans * 0.45) as i64).flat_map(|d| [d as f64, -(d as f64)]);
            let found = moved.filter_map(|d| {
                let (mut at, mut m) = (want + d, 0);
                while m + 1 < n && at > run[m].0 .2 {
                    at -= run[m].0 .2;
                    m += 1;
                }
                let (c, mirror, base) = curves[i + m].as_ref()?;
                // (in the spline's own way; not on a joint)
                let local = if run[m].1 { c.length - at } else { at }.min(c.length - 0.05).max(0.05);
                let sec = sections.get(&base.to_lowercase())?;
                let p = c.point_at(local);
                let side = crate::roads::right(c.heading_at(local));
                let middle = sec.middle() * if *mirror { -1.0 } else { 1.0 };
                let (shafts, half) = sec.shafts();
                let under = p.z + sec.low - DEPTH;
                let feet: Vec<DVec2> = shafts.iter().map(|x| p.truncate() + side * (middle + x)).collect();
                let clear = feet.iter().all(|q| !around.at(*q, half + 0.8).any(|o| o.0 < under));
                let deep = feet.iter().map(|q| doc.height_at(*q).map(|h| under - h as f64)).collect::<Option<Vec<f64>>>()?;
                let (least, most) = (deep.iter().copied().fold(f64::MAX, f64::min), deep.iter().copied().fold(0.0, f64::max));
                let length = LENGTHS.iter().find(|l| **l as f64 >= most + 1.5).or(LENGTHS.last())?;
                (clear && least > 1.0).then_some((m, local, middle, object_of(base, &format!("pillar{length}"))?))
            }).next();
            let Some((m, local, middle, file)) = found else { continue };
            add_one(doc, run[m].0 .0, run[m].0 .1, &file, local, middle, false);
        }
        i += n;
    }
}

/// Whether the deck of `piece` needs a pillar at the chain's end there (`first`: where the
/// chain comes from): nothing holds it, or another viaduct whose next pillar is far.
fn bare_end(doc: &Document, (piece, reversed): &(Piece, bool), first: bool, own: &[i64]) -> bool {
    let Some(s) = doc.spline(piece.0, piece.1) else { return false };
    let start = first != *reversed;
    let next = if start { s.prev_id } else { s.next_id };
    let Some((k, n)) = doc.find_spline(next).filter(|n| !n.1.deleted) else { return true };
    if own.contains(&next) || !read(&n.file).is_some_and(|r| r.1.deck) {
        return false;
    }
    let joint = SplineCurve::from_map(s, tile_origin(piece.0)).point_at(if start { 0.0 } else { s.length }).truncate();
    let index = crate::place::row_index(doc);
    let t = &doc.tiles[&k].tile;
    !rows::rows_on(doc, k, next).into_iter().map(|i| &t.spline_attachments[i]).filter(|a| is_object(&a.file) && !is_end(&a.file)).any(|a| {
        crate::place::row_objects(a, &t.splines, tile_origin(k), &index).iter().any(|o| (o.pose.pos.truncate() - joint).length() < SPAN * 0.5)
    })
}

/// One object on a row of its own, `at` m along spline `id` and `x` m right of its line.
fn add_one(doc: &mut Document, k: TileKey, id: i64, file: &str, at: f64, x: f64, tilt: bool) {
    if let Some(to) = rows::chain_repair(doc, k, id) {
        rows::set_chain_offset(doc, k, id, to);
    }
    let Some(length) = doc.spline(k, id).map(|s| s.length) else { return };
    let p = RowParams { interval: length + 1.0, offset: x, margin_start: at, margin_end: 0.0, tilt, ..Default::default() };
    let row = rows::plan(doc, &[Step { key: k, id, reversed: false, length }], file, &p);
    rows::add(doc, row);
}

/// Whether the viaduct of `s` goes on past its start (or its end) with all it shows there.
fn goes_on(doc: &Document, s: &omsi_map::MapSpline, (base, part): &(String, Part), start: bool) -> bool {
    let Some((_, n)) = doc.find_spline(if start { s.prev_id } else { s.next_id }) else { return false };
    let Some((other, next)) = read(&n.file) else { return false };
    // (laid the other way round, it shows its cross-section mirrored)
    let same_way = if start { n.next_id == s.id } else { n.prev_id == s.id };
    let next = if (n.mirror == s.mirror) == same_way { next } else { Part { left: next.right, right: next.left, ..next } };
    other.eq_ignore_ascii_case(base) && (!next.deck || part.deck) && (next.left || !part.left) && (next.right || !part.right)
}

/// Put the walls across the open ends of these splines as they should be now: none on one
/// that is no viaduct; the pillars of one that is none any more are taken away. Inside an open
/// history step (`road_cover::recap` calls it with the splines an edit has changed).
pub fn recap(doc: &mut Document, hist: &mut History, ids: &[i64]) {
    for &id in ids {
        let Some((k, s)) = doc.find_spline(id).map(|(k, s)| (k, s.clone())) else { continue };
        let now = read(&s.file);
        let old: Vec<usize> = rows::rows_on(doc, k, id).into_iter().filter(|i| {
            let f = &doc.tiles[&k].tile.spline_attachments[*i].file;
            is_end(f) || is_object(f) && !now.as_ref().is_some_and(|n| n.1.deck)
        }).collect();
        if old.is_empty() && now.is_none() {
            continue;
        }
        hist.touch_tile(doc, k);
        hist.touch_global(doc);
        for i in old.into_iter().rev() {
            rows::remove(doc, k, i);
        }
        let Some(now) = now else { continue };
        for (start, at) in [(true, 0.01), (false, s.length - 0.01)] {
            if goes_on(doc, &s, &now, start) {
                continue;
            }
            let Some(file) = end_of(&now.0, now.1, s.mirror) else { continue };
            add_one(doc, k, id, &file, at, 0.0, omsi_geometry::half_cant_width_of(&now.0) > 0.0);
        }
    }
}

/// The places along `segs` where it crosses a road or a track, and how high it has to be
/// there (its line) for that to pass below (`wait` for the types not read yet).
pub fn crossings(doc: &Document, assets: &mut Assets, segs: &[Seg], low: f64, half: f64, but: &[i64], wait: bool) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let total = crate::roads::total_length(segs);
    let around = {
        let span = box_of(segs.iter().flat_map(|s| [0.0, 0.25, 0.5, 0.75, 1.0].map(|f| s.point(s.length * f))));
        if wait { Around::new(doc, assets, span, 40.0, but) } else { Around::seen(doc, assets, span, 40.0, but) }
    };
    let mut before = 0.0;
    for s in segs {
        let n = (s.length / 2.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let at = s.length * i as f64 / n as f64;
            let along = before + at;
            // (its own ends meet the roads they start from and run into)
            if along < 15.0 || along > total - 15.0 {
                continue;
            }
            let side = crate::roads::right(s.heading_at(at));
            let over = [-half, 0.0, half].iter().flat_map(|x| around.at(s.point(at) + side * *x, 0.5)).map(|o| o.0).fold(f64::MIN, f64::max);
            if over > f64::MIN {
                out.push((along, over + HEADROOM + DEPTH - low));
            }
        }
        before += s.length;
    }
    out
}

#[cfg(test)]
mod tests;
