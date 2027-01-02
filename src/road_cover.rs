//! The cover of a road: a face from either edge down into the ground, and a wall across each
//! end nothing goes on from, so that the void under it is never seen.
//!
//! The sides are part of a copy of the road type written into the content folder (the type
//! itself is never changed): a covered piece names that copy, so its cover goes wherever it
//! goes. The ends are a small object on a row of its own. Both are plain OMSI files.

use std::path::{Path, PathBuf};

use glam::{Vec2, Vec3};
use tramo_mesh::{Material, Mesh};

use crate::assets::Assets;
use crate::doc::{tile_origin, Document, Sel, TileKey};
use crate::editor::Editor;
use crate::history::History;
use crate::i18n::tr;
use crate::install::Roots;
use crate::road_edges::{is_road, off_ground, Edges};
use crate::rows::{self, RowParams, Step};
use crate::sli::{El, Pnt, Profile, Sli};

const SPLINES: &str = "Splines\\";
const PLACE: &str = "Splines\\Tramo\\covers\\";
const CAPS: &str = "sceneryobjects\\tramo\\covers\\";

/// How far inside the edge a side stands (m): nearer than 1 cm, OMSI takes it for a part of
/// the road's surface when it cuts the ground.
const INSET: f64 = 0.012;

fn strip_start<'a>(s: &'a str, start: &str) -> Option<&'a str> {
    s.get(..start.len()).filter(|p| p.eq_ignore_ascii_case(start)).map(|_| &s[start.len()..])
}

/// The road type a covered one was made from (None: `rel` is no covered type).
pub fn base_of(rel: &str) -> Option<String> {
    let rel = rel.replace('/', "\\");
    let (base, deep) = strip_start(&rel, PLACE)?.rsplit_once("_cover")?;
    let deep = deep.get(..deep.len().checked_sub(4)?)?;
    (!deep.is_empty() && deep.bytes().all(|b| b.is_ascii_digit())).then(|| format!("{SPLINES}{base}.sli"))
}

/// The covered type of `base`, its sides `dm` decimetres deep.
fn cover_of(base: &str, dm: u32) -> Option<String> {
    let base = base.replace('/', "\\");
    let below = strip_start(&base, SPLINES).filter(|b| !b.contains(".."))?;
    let stem = below.get(..below.len().checked_sub(4)?)?;
    Some(format!("{PLACE}{stem}_cover{dm}.sli"))
}

/// The wall across an end of a road of the covered type `cover`.
fn cap_of(cover: &str, mirror: bool) -> String {
    let stem = &cover[SPLINES.len()..cover.len() - 4];
    format!("Sceneryobjects\\{}{}.sco", stem.replace('/', "\\"), if mirror { "_m" } else { "" })
}

pub fn is_cap(rel: &str) -> bool {
    rel.replace('/', "\\").to_lowercase().starts_with(CAPS)
}

/// A face that looks up: its texture, its left and its right point.
type Face = (usize, Pnt, Pnt);

fn faces(s: &Sli) -> Vec<Face> {
    // (as `Edges::of` takes them)
    let up = |f: &Face| f.2.x - f.1.x > 1e-4 && [f.1.h, f.2.h].iter().all(|h| (-8.0..2.0).contains(h));
    s.profiles.iter().flat_map(|p| p.pts.windows(2).map(|w| (p.tex, w[0], w[1]))).filter(up).collect()
}

/// The sides of a road with these faces, `depth` deep (each a profile that looks out), and
/// the texture, its scale (per metre) and the height of the foot for its ends.
fn sides(s: &Sli, faces: &[Face], depth: f64) -> Option<([Profile; 2], usize, f64, f64)> {
    let opaque = |f: &Face| s.textures.get(f.0).is_some_and(|t| t.alpha.unwrap_or(0) == 0);
    let left = faces.iter().min_by(|a, b| a.1.x.total_cmp(&b.1.x).then(a.1.h.total_cmp(&b.1.h)))?;
    let right = faces.iter().min_by(|a, b| b.2.x.total_cmp(&a.2.x).then(a.2.h.total_cmp(&b.2.h)))?;
    let side = |face: &Face, edge: Pnt, inner: Pnt| {
        let look = if opaque(face) { face } else { faces.iter().find(|f| opaque(f)).unwrap_or(face) };
        let scale = ((look.2.u - look.1.u) / (look.2.x - look.1.x)).abs();
        let scale = if scale > 1e-3 { scale } else { 0.2 };
        let t = (INSET / (inner.x - edge.x).abs()).min(1.0);
        let top = Pnt { x: edge.x + (inner.x - edge.x) * t, h: edge.h + (inner.h - edge.h) * t, u: edge.u, v: look.1.v };
        (look.0, scale, top, Pnt { h: top.h - depth, u: top.u + scale * depth, ..top })
    };
    let (lt, _, ltop, lfoot) = side(left, left.1, left.2);
    let (rt, scale, rtop, rfoot) = side(right, right.2, right.1);
    let foot = faces.iter().flat_map(|f| [f.1.h, f.2.h]).fold(lfoot.h.min(rfoot.h), f64::min);
    Some(([Profile { tex: lt, pts: vec![lfoot, ltop] }, Profile { tex: rt, pts: vec![rtop, rfoot] }], rt, scale, foot))
}

/// The wall under these faces down to `foot`, seen from both ways along the road.
fn cap_mesh(faces: &[Face], foot: f64, scale: f64, mirror: bool) -> Mesh {
    let mut m = Mesh::default();
    for (_, a, b) in faces {
        let (a, b) = if mirror { ((-b.x, b.h), (-a.x, a.h)) } else { ((a.x, a.h), (b.x, b.h)) };
        for back in [false, true] {
            let mut pts = [a, b, (b.0, foot), (a.0, foot)];
            if back {
                pts.reverse();
            }
            let verts = pts.iter().map(|p| m.add_vertex(Vec3::new(p.0 as f32, 0.0, p.1 as f32))).collect();
            let uvs = pts.iter().map(|p| Vec2::new((p.0 * scale) as f32, (-p.1 * scale) as f32)).collect();
            m.add_face(verts, uvs, 0);
        }
    }
    m
}

/// Write the covered type of `base` and the walls for its ends into the content folder; the
/// type's relative path.
fn write(roots: &Roots, base: &str, dm: u32) -> anyhow::Result<String> {
    let none = || anyhow::anyhow!("{} {base}", tr("This road type can't be covered:"));
    let rel = cover_of(base, dm).ok_or_else(none)?;
    let from = [&roots.content, &roots.omsi].iter().map(|r| omsi_cfg::resolve_path(r, base)).find(|p| p.is_file()).ok_or_else(none)?;
    let mut s = Sli::from_bytes(&std::fs::read(&from)?);
    let faces = faces(&s);
    let (new, tex, scale, foot) = sides(&s, &faces, dm as f64 / 10.0).ok_or_else(none)?;
    let out = |rel: &str| -> anyhow::Result<(PathBuf, PathBuf)> {
        let p = omsi_cfg::resolve_path(&roots.content, rel);
        let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
        std::fs::create_dir_all(&dir)?;
        Ok((p, dir))
    };
    let (path, dir) = out(&rel)?;
    let names: Vec<String> = s.textures.iter().map(|t| t.file.clone()).collect();
    crate::lanes_edit::bring_textures(roots, &from, &names, &dir.join("texture"))?;
    // (a picture named by a path from the type's own folder now lies beside its copy)
    for t in s.textures.iter_mut().filter(|t| t.file.contains(['\\', '/'])) {
        t.file = t.name().to_string();
    }
    s.profiles.extend(new.into_iter().map(El::new));
    crate::doc::safe::write_atomic(&path, &s.to_bytes())?;
    let texture = s.textures.get(tex).map(|t| t.name().to_string());
    for mirror in [false, true] {
        let (sco, dir) = out(&cap_of(&rel, mirror))?;
        std::fs::create_dir_all(dir.join("model"))?;
        crate::lanes_edit::bring_textures(roots, &from, names.get(tex).map(std::slice::from_ref).unwrap_or_default(), &dir.join("texture"))?;
        let stem = sco.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let (x, _) = tramo_mesh::export::to_x(&cap_mesh(&faces, foot, scale, mirror), &[Material { texture: texture.clone(), ..Default::default() }]);
        crate::doc::safe::write_atomic(&dir.join("model").join(format!("{stem}.x")), &omsi_cfg::encode_text(&x.replace('\n', "\r\n")))?;
        let text = format!("File created with Tramo\n\n[friendlyname]\n{stem}\n\n[groups]\n2\nTramo\nCovers\n\n[mesh]\n{stem}.x\n\n[nocollision]\n\n");
        crate::doc::safe::write_atomic(&sco, &omsi_cfg::encode_text(&text.replace('\n', "\r\n")))?;
    }
    crate::hot::own_change();
    Ok(rel)
}

/// These splines and those linked to them.
pub fn with_linked(doc: &Document, ids: &[i64]) -> Vec<i64> {
    let mut all: Vec<i64> = ids.iter().filter_map(|id| doc.find_spline(*id)).flat_map(|(_, s)| [s.id, s.prev_id, s.next_id]).filter(|id| *id != 0).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// Whether the cover of `s` goes on past its start (or its end) with the same cross-section.
fn goes_on(doc: &Document, s: &omsi_map::MapSpline, start: bool) -> bool {
    let Some((_, n)) = doc.find_spline(if start { s.prev_id } else { s.next_id }) else { return false };
    // (laid the other way round, it shows its cross-section mirrored)
    let same_way = if start { n.next_id == s.id } else { n.prev_id == s.id };
    let (a, b) = (base_of(&s.file), base_of(&n.file));
    a.is_some() && a.map(|f| f.to_lowercase()) == b.map(|f| f.to_lowercase()) && (n.mirror == s.mirror) == same_way
}

/// Put the walls across the open ends of these splines as they should be now: none on one
/// without a cover. Inside an open history step.
pub fn recap(doc: &mut Document, hist: &mut History, ids: &[i64]) {
    crate::viaduct::recap(doc, hist, ids);
    for &id in ids {
        let Some((k, s)) = doc.find_spline(id).map(|(k, s)| (k, s.clone())) else { continue };
        let old: Vec<usize> = rows::rows_on(doc, k, id).into_iter().filter(|i| is_cap(&doc.tiles[&k].tile.spline_attachments[*i].file)).collect();
        let base = base_of(&s.file);
        if old.is_empty() && base.is_none() {
            continue;
        }
        hist.touch_tile(doc, k);
        hist.touch_global(doc);
        for i in old.into_iter().rev() {
            rows::remove(doc, k, i);
        }
        let Some(base) = base else { continue };
        if let Some(to) = rows::chain_repair(doc, k, id) {
            rows::set_chain_offset(doc, k, id, to);
        }
        // (1 cm in, clear of what the road meets there)
        // shortcut: a wall stands square across the road, one for a skewed end would need an object of its own
        for (start, at) in [(true, 0.01), (false, s.length - 0.01)] {
            if goes_on(doc, &s, start) {
                continue;
            }
            let p = RowParams { interval: s.length + 1.0, offset: 0.0, margin_start: at, margin_end: 0.0, tilt: omsi_geometry::half_cant_width_of(&base) > 0.0, ..Default::default() };
            let wall = rows::plan(doc, &[Step { key: k, id, reversed: false, length: s.length }], &cap_of(&s.file, s.mirror), &p);
            rows::add(doc, wall);
        }
    }
}

impl Editor {
    /// Cover the sides and open ends of the selected roads, or take their covers off; one undo
    /// step. Bridges and tunnels, tracks and everything not selected are left alone. How many
    /// roads were changed.
    pub fn cover_roads(&mut self, assets: &mut Assets, roots: &Roots, on: bool) -> usize {
        let sels = self.selection();
        let Some(doc) = self.doc.as_ref() else { return 0 };
        // (each road with its own type, and how deep a side it needs)
        let mut roads: Vec<(TileKey, i64, String, f64)> = Vec::new();
        let (mut bridges, mut loading) = (0, 0);
        for s in &sels {
            let Sel::Spline(k, id) = *s else { continue };
            let Some(sp) = doc.spline(k, id).filter(|s| s.length > 1e-3) else { continue };
            let base = base_of(&sp.file);
            if !on {
                roads.extend(base.map(|b| (k, id, b, 0.0)));
                continue;
            }
            if crate::viaduct::base_of(&sp.file).is_some() {
                bridges += 1;
                continue;
            }
            let Some(m) = assets.spline(&sp.file) else {
                loading += 1;
                continue;
            };
            let Some(e) = Edges::of(&m).filter(|_| is_road(&m)) else { continue };
            let along = e.along(sp, tile_origin(k));
            if off_ground(doc, &along) {
                bridges += 1;
                continue;
            }
            let over = along.iter().flat_map(|(l, r)| [l, r]).filter_map(|p| Some(p.z - doc.height_at(p.truncate())? as f64)).fold(0.0, f64::max);
            roads.push((k, id, base.unwrap_or_else(|| sp.file.clone()), over));
        }
        if roads.is_empty() {
            self.toast(if loading > 0 {
                tr("The models are not loaded yet")
            } else if bridges > 0 {
                tr("Bridges and tunnels are left as they are")
            } else {
                tr("Select the road whose sides to cover")
            });
            return 0;
        }
        if on {
            // (one depth for each type, so that the pieces of a road stay of one type)
            let mut made: std::collections::HashMap<String, (String, f64)> = Default::default();
            for (_, _, base, over) in &roads {
                let d = made.entry(base.to_lowercase()).or_insert((base.clone(), 0.0));
                d.1 = d.1.max(*over);
            }
            for m in made.values_mut() {
                // (at least 1 m, in steps of half a metre)
                match write(roots, &m.0, ((m.1 + 0.3).max(1.0) * 2.0).ceil() as u32 * 5) {
                    Ok(rel) => m.0 = rel,
                    Err(e) => {
                        self.error(format!("{e}"));
                        return 0;
                    }
                }
            }
            for r in &mut roads {
                r.2 = made[&r.2.to_lowercase()].0.clone();
            }
            assets.forget_failed();
        }
        self.history.begin(if on { tr("Cover the sides") } else { tr("Take the cover off") });
        let doc = self.doc.as_mut().unwrap();
        for (k, id, file, _) in &roads {
            self.history.touch_tile(doc, *k);
            let Some(t) = doc.tiles.get_mut(k) else { continue };
            if let Some(s) = t.tile.splines.iter_mut().find(|s| s.id == *id && !s.deleted) {
                s.file = file.clone();
            }
            t.touch_content();
        }
        let ids = with_linked(doc, &roads.iter().map(|r| r.1).collect::<Vec<_>>());
        recap(doc, &mut self.history, &ids);
        self.history.commit();
        let mut said = format!("{} {}", if on { tr("Roads with covered sides:") } else { tr("Covers taken off roads:") }, roads.len());
        if bridges > 0 {
            said += &format!(". {} {bridges}", tr("Bridges and tunnels left alone:"));
        }
        self.toast(said);
        roads.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selection::tests::{add_spline, flat_map};

    const ROAD: &str = "[texture]\r\nroad.bmp\r\n\r\n[texture]\r\n..\\texture\\edge.tga\r\n[matl_alpha]\r\n2\r\n\r\n[heightprofile]\r\n-5.78\r\n6.2\r\n0\r\n0\r\n\r\n[profile]\r\n0\r\n[profilepnt]\r\n-5.78\r\n0.01\r\n0\r\n0.1\r\n[profilepnt]\r\n-3\r\n0.1\r\n0.5\r\n0.1\r\n\r\n[profile]\r\n1\r\n[profilepnt]\r\n-3\r\n0.1\r\n0\r\n0.1\r\n[profilepnt]\r\n6.2\r\n0.02\r\n1\r\n0.1\r\n\r\n[path]\r\n0\r\n0\r\n0.1\r\n3\r\n0\r\n";

    /// A content folder with the road type above, 5.78 m wide on the left and 6.2 m on the
    /// right, and its assets.
    fn content(name: &str) -> (Roots, Assets) {
        let roots = crate::doc::tests::scratch(name);
        std::fs::create_dir_all(roots.content.join("Splines").join("texture")).unwrap();
        std::fs::write(roots.content.join("Splines").join("road.sli"), ROAD).unwrap();
        std::fs::write(roots.content.join("Splines").join("texture").join("road.bmp"), b"picture").unwrap();
        let mut a = Assets::new(roots.omsi.clone(), roots.content.clone());
        a.spline_wait("Splines\\road.sli", 5000).expect("it loads");
        (roots, a)
    }

    /// Roads 1 and 2, one after the other, 1.4 m over flat ground.
    fn editor(mirror: bool) -> Editor {
        let mut doc = flat_map(1);
        add_spline(&mut doc, (0, 0), 1, 100.0, 100.0, 0.0, 40.0, 0, 2);
        add_spline(&mut doc, (0, 0), 2, 100.0, 140.0, 0.0, 30.0, 1, 0);
        for s in &mut doc.tiles.get_mut(&(0, 0)).unwrap().tile.splines {
            (s.pos[2], s.mirror) = (1.4, mirror);
        }
        let mut ed = Editor::default();
        ed.open(doc);
        ed
    }

    /// Where the walls stand: how far north of the start of road 1.
    fn walls(ed: &Editor) -> Vec<f64> {
        let doc = ed.doc.as_ref().unwrap();
        let t = &doc.tiles[&(0, 0)].tile;
        let rows = crate::place::row_index(doc);
        let caps = t.spline_attachments.iter().filter(|a| is_cap(&a.file));
        let mut v: Vec<f64> = caps.flat_map(|a| crate::place::row_objects(a, &t.splines, tile_origin((0, 0)), &rows)).map(|o| o.pose.pos.y - 100.0).collect();
        v.sort_by(f64::total_cmp);
        v
    }

    #[test]
    fn a_covered_type_tells_what_it_was_made_from() {
        let c = cover_of("splines/((BV)) Vale/road_cover5.SLI", 15).unwrap();
        assert_eq!(c, "Splines\\Tramo\\covers\\((BV)) Vale\\road_cover5_cover15.sli");
        assert_eq!(base_of(&c).as_deref(), Some("Splines\\((BV)) Vale\\road_cover5.sli"));
        assert!(is_cap(&cap_of(&c, true)) && cap_of(&c, true).ends_with("_cover15_m.sco"));
        assert_eq!(base_of("Splines\\road_cover15.sli"), None);
        assert_eq!(cover_of("Splines\\..\\road.sli", 15), None);
    }

    #[test]
    fn the_cover_closes_both_sides_from_the_edge_to_the_ground() {
        for mirror in [false, true] {
            let (roots, mut assets) = content(if mirror { "cover-m" } else { "cover" });
            let mut ed = editor(mirror);
            ed.set_selection(vec![Sel::Spline((0, 0), 1), Sel::Spline((0, 0), 2)]);
            assert_eq!(ed.cover_roads(&mut assets, &roots, true), 2);
            let s = ed.doc.as_ref().unwrap().spline((0, 0), 1).unwrap().clone();
            assert_eq!(base_of(&s.file).as_deref(), Some("Splines\\road.sli"));
            // the original as it was; the copy with its picture, and as wide as the original
            assert_eq!(std::fs::read_to_string(roots.content.join("Splines").join("road.sli")).unwrap(), ROAD);
            let m = assets.spline_wait(&s.file, 5000).expect("the copy loads");
            assert!(m.materials[0].texture.as_ref().is_some_and(|t| t.ends_with("Tramo/covers/texture/road.bmp") || t.ends_with("Tramo\\covers\\texture\\road.bmp")), "{:?}", m.materials[0].texture);
            assert_eq!(Edges::of(&m).map(|e| (e.left.0, e.right.0)), Edges::of(&assets.spline("Splines\\road.sli").unwrap()).map(|e| (e.left.0, e.right.0)));
            // as it is drawn: faces that look out at either edge, from it to under the ground
            let c = omsi_geometry::SplineCurve::from_map(&s, tile_origin((0, 0)));
            let mesh = omsi_geometry::build_spline_mesh(&m.def, &c, s.mirror, glam::DVec3::ZERO);
            let (west, east) = if mirror { (-6.2, 5.78) } else { (-5.78, 6.2) };
            for (x, out) in [(west, -1.0), (east, 1.0)] {
                let near = |i: &u32| (mesh.positions[*i as usize].x - (100.0 + x)).abs() < 0.02;
                let side: Vec<u32> = mesh.indices.chunks(3).filter(|t| t.iter().all(near)).flatten().copied().collect();
                assert!(!side.is_empty(), "a side at {x}");
                let z = |f: fn(f32, f32) -> f32, from: f32| side.iter().map(|i| mesh.positions[*i as usize].z).fold(from, f);
                assert!((z(f32::max, f32::MIN) - 1.41).abs() < 0.02, "from the edge at {x}: {}", z(f32::max, f32::MIN));
                assert!(z(f32::min, f32::MAX) < -0.1, "into the ground at {x}: {}", z(f32::min, f32::MAX));
                assert!(side.iter().all(|i| mesh.normals[*i as usize].x * out > 0.9), "it looks out at {x}");
            }
            // a wall at either end of the two, none between them, and its files are there
            let at = walls(&ed);
            assert!(at.len() == 2 && (at[0] - 0.01).abs() < 1e-3 && (at[1] - 69.99).abs() < 1e-3, "{at:?}");
            assert!(omsi_cfg::resolve_path(&roots.content, &cap_of(&s.file, mirror)).is_file());
            let _ = std::fs::remove_dir_all(&roots.content);
        }
    }

    #[test]
    fn a_wall_reaches_from_the_surface_to_its_foot_on_the_right_side() {
        let f = faces(&Sli::parse(ROAD));
        for mirror in [false, true] {
            let m = cap_mesh(&f, -1.5, 0.2, mirror);
            let (lo, hi) = m.bounds().unwrap();
            let (l, r) = if mirror { (-6.2, 5.78) } else { (-5.78, 6.2) };
            assert!((lo.x - l).abs() < 1e-4 && (hi.x - r).abs() < 1e-4 && (lo.z + 1.5).abs() < 1e-4 && (hi.z - 0.1).abs() < 1e-4, "{lo:?} {hi:?}");
            assert!((0..m.faces.len()).all(|i| (m.face_normal(i).y.abs() - 1.0).abs() < 1e-4));
        }
    }

    #[test]
    fn a_cover_goes_on_undo_and_with_the_tick_and_only_the_chosen_piece_gets_one() {
        let (roots, mut assets) = content("cover-undo");
        let mut ed = editor(false);
        let file = |ed: &Editor, id: i64| ed.doc.as_ref().unwrap().spline((0, 0), id).unwrap().file.clone();
        ed.set_selection(vec![Sel::Spline((0, 0), 1)]);
        assert_eq!(ed.cover_roads(&mut assets, &roots, true), 1);
        assert_eq!(file(&ed, 2), "Splines\\road.sli");
        assert_eq!(walls(&ed).len(), 2);
        ed.undo();
        assert_eq!(file(&ed, 1), "Splines\\road.sli");
        assert!(walls(&ed).is_empty(), "one undo takes all of it back");
        ed.set_selection(vec![Sel::Spline((0, 0), 1)]);
        // covered piece by piece, the wall between the two goes; taken off one, it is back
        ed.cover_roads(&mut assets, &roots, true);
        ed.set_selection(vec![Sel::Spline((0, 0), 2)]);
        ed.cover_roads(&mut assets, &roots, true);
        assert_eq!(walls(&ed).len(), 2);
        ed.cover_roads(&mut assets, &roots, false);
        assert_eq!(file(&ed, 2), "Splines\\road.sli");
        let at = walls(&ed);
        assert!(at.len() == 2 && (at[1] - 39.99).abs() < 1e-3, "{at:?}");
        // the covered one's neighbour deleted, or a bridge: nothing else changes
        ed.delete_selected();
        assert_eq!(walls(&ed).len(), 2);
        ed.doc.as_mut().unwrap().tiles.get_mut(&(0, 0)).unwrap().tile.splines.iter_mut().find(|s| s.id == 1).unwrap().pos[2] = 6.0;
        ed.set_selection(vec![Sel::Spline((0, 0), 1)]);
        ed.cover_roads(&mut assets, &roots, false);
        assert_eq!(ed.cover_roads(&mut assets, &roots, true), 0, "a bridge gets no cover");
        let _ = std::fs::remove_dir_all(&roots.content);
    }
}
