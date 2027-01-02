//! Two edits made from the same state of a tile (or of the global settings, or the groups)
//! joined into one: what only one of them changed is taken from it, and what both changed
//! the same way is that. Where both changed one thing differently there is no joining them
//! (`None`), but for single points of the ground and of the paint: there the state already
//! with the others stays, and how many such points there were is told.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use omsi_map::{GlobalCfg, MapObject, MapSpline, SplineAttachment, Tile};

use crate::doc::{next_rev, TileDoc, TileKey};
use crate::mapgroups::MapGroup;

/// What is joined: `base` as both edits were made from, `mine`, `theirs`. `base` may be given
/// twice, once as each side has it: a tile that went over the network reads back with its
/// numbers as the file writes them, so each side is compared with its own.
pub struct Sides<'a, T: ?Sized> {
    pub my_base: &'a T,
    pub mine: &'a T,
    pub their_base: &'a T,
    pub theirs: &'a T,
}

impl<'a, T> Sides<'a, T> {
    pub fn new(base: &'a T, mine: &'a T, theirs: &'a T) -> Sides<'a, T> {
        Sides { my_base: base, mine, their_base: base, theirs }
    }

    fn of<U>(&self, f: impl Fn(&'a T) -> &'a U) -> Sides<'a, U> {
        Sides { my_base: f(self.my_base), mine: f(self.mine), their_base: f(self.their_base), theirs: f(self.theirs) }
    }
}

/// One value, taken whole.
fn one<T: Clone + PartialEq>(s: Sides<T>) -> Option<T> {
    if s.mine == s.my_base || s.mine == s.theirs {
        Some(s.theirs.clone())
    } else if s.theirs == s.their_base {
        Some(s.mine.clone())
    } else {
        None
    }
}

/// A list whose things are told apart by a key. Theirs keep their order, what is new in mine
/// comes after them. `join`: one thing both changed (base, mine, theirs).
fn list<T: Clone + PartialEq, K: Hash + Eq>(s: Sides<Vec<T>>, key: impl Fn(&T) -> K, join: impl Fn(&T, &T, &T) -> Option<T>) -> Option<Vec<T>> {
    if s.mine == s.my_base || s.mine == s.theirs {
        return Some(s.theirs.clone());
    }
    if s.theirs == s.their_base {
        return Some(s.mine.clone());
    }
    // (a key twice in one list: nothing tells the two apart)
    let by_key = |v: &'_ Vec<T>| -> Option<HashMap<K, usize>> {
        let m: HashMap<K, usize> = v.iter().enumerate().map(|(i, t)| (key(t), i)).collect();
        (m.len() == v.len()).then_some(m)
    };
    let (mb, m, tb, t) = (by_key(s.my_base)?, by_key(s.mine)?, by_key(s.their_base)?, by_key(s.theirs)?);
    let mut out = Vec::with_capacity(s.theirs.len() + 8);
    for their in s.theirs {
        let k = key(their);
        let they_changed = tb.get(&k).map(|&i| s.their_base[i] != *their);
        match (mb.get(&k), m.get(&k)) {
            (Some(&b), Some(&i)) => {
                let (base, mine) = (&s.my_base[b], &s.mine[i]);
                out.push(if mine == base || mine == their {
                    their.clone()
                } else if they_changed == Some(false) {
                    mine.clone()
                } else {
                    join(base, mine, their)?
                });
            }
            // (taken away here: gone, unless they changed it)
            (Some(_), None) if they_changed == Some(false) => {}
            (Some(_), None) => return None,
            (None, Some(&i)) if s.mine[i] == *their => out.push(their.clone()),
            (None, Some(_)) => return None,
            (None, None) => out.push(their.clone()),
        }
    }
    for mine in s.mine {
        let k = key(mine);
        if t.contains_key(&k) {
            continue;
        }
        match mb.get(&k) {
            None => out.push(mine.clone()),
            Some(&b) if s.my_base[b] == *mine => {}
            Some(_) => return None,
        }
    }
    Some(out)
}

/// A road both changed: its links to the one before and the one after are joined one by one
/// (two people going on from its two ends), where its texture starts is as they have it.
fn spline(base: &MapSpline, mine: &MapSpline, theirs: &MapSpline) -> Option<MapSpline> {
    let bare = |s: &MapSpline| MapSpline { prev_id: 0, next_id: 0, tex_offset: 0.0, map_chain_offset: None, ..s.clone() };
    let mut out = one(Sides::new(&bare(base), &bare(mine), &bare(theirs)))?;
    out.prev_id = one(Sides::new(&base.prev_id, &mine.prev_id, &theirs.prev_id))?;
    out.next_id = one(Sides::new(&base.next_id, &mine.next_id, &theirs.next_id))?;
    let offset = |s: &MapSpline| (s.tex_offset, s.map_chain_offset);
    (out.tex_offset, out.map_chain_offset) = one(Sides::new(&offset(base), &offset(mine), &offset(theirs))).unwrap_or(offset(theirs));
    Some(out)
}

/// A spline attachment with the spline it stands on by IDCode instead of by its place in the
/// tile's list (which another's new or removed road moves).
#[derive(Clone, PartialEq)]
struct Attached {
    a: SplineAttachment,
    /// (one that names no spline of the tile keeps its number)
    on: Result<i64, i32>,
}

fn attached(t: &Tile) -> Vec<Attached> {
    t.spline_attachments
        .iter()
        .map(|a| {
            let on = usize::try_from(a.spline_index).ok().and_then(|i| t.splines.get(i)).map(|s| s.id).ok_or(a.spline_index);
            Attached { a: SplineAttachment { spline_index: 0, ..a.clone() }, on }
        })
        .collect()
}

/// The roads of a tile and what stands along them.
fn roads(s: &Sides<Tile>) -> Option<(Vec<MapSpline>, Vec<SplineAttachment>)> {
    let same = |a: &Tile, b: &Tile| a.splines == b.splines && a.spline_attachments == b.spline_attachments;
    if same(s.mine, s.my_base) || same(s.mine, s.theirs) {
        return Some((s.theirs.splines.clone(), s.theirs.spline_attachments.clone()));
    }
    if same(s.theirs, s.their_base) {
        return Some((s.mine.splines.clone(), s.mine.spline_attachments.clone()));
    }
    // (roads of an old tile that go on from whichever is written before them)
    if [s.my_base, s.mine, s.theirs].iter().any(|t| t.splines.iter().any(|p| p.linked)) {
        return None;
    }
    let splines = list(s.of(|t| &t.splines), |p| p.id, spline)?;
    let (mb, m, tb, t) = (attached(s.my_base), attached(s.mine), attached(s.their_base), attached(s.theirs));
    let on = list(Sides { my_base: &mb, mine: &m, their_base: &tb, theirs: &t }, |a| a.a.id, |b, m, t| one(Sides::new(b, m, t)))?;
    let place: HashMap<i64, usize> = splines.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    if place.len() != splines.len() {
        return None;
    }
    let attachments = on
        .into_iter()
        .map(|a| {
            let spline_index = match a.on {
                // (its road is gone: one put a lamp where the other took the road away)
                Ok(id) => *place.get(&id)? as i32,
                Err(i) => i,
            };
            Some(SplineAttachment { spline_index, ..a.a })
        })
        .collect::<Option<Vec<_>>>()?;
    Some((splines, attachments))
}

fn contents(s: &Sides<Tile>) -> Option<Tile> {
    let whole = |_: &MapObject, _: &MapObject, _: &MapObject| None;
    let (splines, spline_attachments) = roads(s)?;
    let objects = list(s.of(|t| &t.objects), |o| o.id, whole)?;
    let attach_objects = list(s.of(|t| &t.attach_objects), |o| o.id, whole)?;
    // (something hung on an object the other took away)
    let there: HashSet<i64> = objects.iter().chain(&attach_objects).map(|o| o.id).collect();
    let hangs = |t: &Tile, id: i64| t.objects.iter().chain(&t.attach_objects).any(|o| o.id == id);
    if attach_objects.iter().filter_map(|o| o.parent_id).any(|p| !there.contains(&p) && (hangs(s.mine, p) || hangs(s.theirs, p))) {
        return None;
    }
    let mut out = s.theirs.clone();
    out.path = s.mine.path.clone();
    (out.splines, out.spline_attachments, out.objects, out.attach_objects) = (splines, spline_attachments, objects, attach_objects);
    out.version = one(s.of(|t| &t.version))?;
    out.has_terrain = one(s.of(|t| &t.has_terrain))?;
    out.has_water = one(s.of(|t| &t.has_water))?;
    out.variable_terrain = one(s.of(|t| &t.variable_terrain))?;
    out.variable_terrain_lightmap = one(s.of(|t| &t.variable_terrain_lightmap))?;
    out.chrono_changes = one(s.of(|t| &t.chrono_changes))?;
    out.unknown_keywords = one(s.of(|t| &t.unknown_keywords))?;
    out.terrain_from = s.mine.terrain_from.clone();
    out.water_from = s.mine.water_from.clone();
    Some(out)
}

/// Points of a grid; those both changed differently stay theirs and are counted.
fn points<T: Copy + PartialEq>(s: Sides<[T]>, overlap: &mut usize) -> Option<Vec<T>>
where
    [T]: PartialEq,
{
    let n = s.theirs.len();
    if [s.my_base, s.mine, s.their_base].iter().any(|v| v.len() != n) {
        return None;
    }
    if s.mine == s.my_base {
        return Some(s.theirs.to_vec());
    }
    let mut out = s.theirs.to_vec();
    for i in 0..n {
        if s.mine[i] == s.my_base[i] || s.mine[i] == s.theirs[i] {
            continue;
        }
        if s.theirs[i] == s.their_base[i] {
            out[i] = s.mine[i];
        } else {
            *overlap += 1;
        }
    }
    Some(out)
}

/// Two edits of a tile joined, and how many points of the ground and the paint both changed.
/// What the editor keeps beside a tile (its chrono patches, the files it could not read) is mine.
pub fn tile(s: Sides<TileDoc>) -> Option<(TileDoc, usize)> {
    let mut overlap = 0;
    let tile = contents(&s.of(|t| &t.tile))?;
    let cells = one(s.of(|t| &t.terrain.cells))?;
    let mut terrain = s.theirs.terrain.clone();
    terrain.cells = cells;
    terrain.heights = points(Sides { my_base: &s.my_base.terrain.heights[..], mine: &s.mine.terrain.heights, their_base: &s.their_base.terrain.heights, theirs: &s.theirs.terrain.heights }, &mut overlap)?;
    let water = one(s.of(|t| &t.water))?;
    let masks = if s.mine.masks == s.my_base.masks {
        s.theirs.masks.clone()
    } else if s.theirs.masks == s.their_base.masks {
        s.mine.masks.clone()
    } else {
        let n = s.theirs.masks.len();
        if [s.my_base, s.mine, s.their_base].iter().any(|t| t.masks.len() != n) {
            return None;
        }
        (0..n)
            .map(|i| {
                let all = [&s.my_base.masks[i], &s.mine.masks[i], &s.their_base.masks[i], &s.theirs.masks[i]];
                let Some(size) = all.iter().find_map(|m| m.as_ref().map(|m| m.len())) else { return Some(None) };
                // (a layer not painted on this tile yet: all of it clear)
                let clear = vec![0u8; size];
                let of = |m: &'_ Option<Vec<u8>>| m.as_deref().map(<[u8]>::to_vec).unwrap_or_else(|| clear.clone());
                let [a, b, c, d] = all.map(of);
                points(Sides { my_base: &a[..], mine: &b, their_base: &c, theirs: &d }, &mut overlap).map(Some)
            })
            .collect::<Option<Vec<_>>>()?
    };
    Some((TileDoc { tile, terrain, masks, chrono: s.mine.chrono.clone(), water, terrain_rev: next_rev(), mask_rev: next_rev(), content_rev: next_rev(), dirty: true, unread: s.mine.unread.clone() }, overlap))
}

/// The map's tile list.
pub fn order(s: Sides<Vec<TileKey>>) -> Option<Vec<TileKey>> {
    list(s, |k| *k, |_, _, _| None)
}

/// The global settings, one by one. The next IDCode and the path stay this editor's.
pub fn global(s: Sides<GlobalCfg>) -> Option<GlobalCfg> {
    let mut g = s.mine.clone();
    macro_rules! each {
        ($($f:ident),*) => { $( g.$f = one(s.of(|g| &g.$f))?; )* };
    }
    each!(name, friendly_name, description, world_coordinates, dyn_helper_active, real_rail, left_hand_traffic, transport, background_image, map_cam, money_system, ticket_pack, repair_time_min, years, real_year_offset, standard_depot, ground_textures, seasons, traffic_density_road, traffic_density_passenger, entry_points, spline_obj_types, scen_obj_list, traffic_rules, bays, unknown_keywords);
    g.raw_tiles = order(s.of(|g| &g.raw_tiles))?;
    // (a tile's place in the list follows from the list)
    let bare = |g: &GlobalCfg| g.tiles.iter().map(|t| omsi_map::MapTileRef { index: 0, ..t.clone() }).collect::<Vec<_>>();
    let (mb, m, tb, t) = (bare(s.my_base), bare(s.mine), bare(s.their_base), bare(s.theirs));
    g.tiles = list(Sides { my_base: &mb, mine: &m, their_base: &tb, theirs: &t }, |t| (t.x, t.y), |b, m, t| one(Sides::new(b, m, t)))?;
    for t in &mut g.tiles {
        t.index = g.raw_tiles.iter().position(|k| *k == (t.x, t.y)).unwrap_or(0);
    }
    Some(g)
}

pub fn groups(s: Sides<Vec<MapGroup>>) -> Option<Vec<MapGroup>> {
    list(s, |g| g.name.clone(), |_, _, _| None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::Document;
    use crate::selection::tests::{add_object, add_spline, flat_map};

    const K: TileKey = (0, 0);

    fn base() -> Document {
        let mut d = flat_map(1);
        add_object(&mut d, K, 1, 10.0, 10.0);
        add_object(&mut d, K, 2, 20.0, 20.0);
        add_spline(&mut d, K, 10, 30.0, 40.0, 0.0, 50.0, 0, 0);
        add_spline(&mut d, K, 11, 90.0, 40.0, 0.0, 50.0, 0, 0);
        d
    }

    fn edited(f: impl FnOnce(&mut Document)) -> TileDoc {
        let mut d = base();
        f(&mut d);
        d.tiles.remove(&K).unwrap()
    }

    fn join(mine: impl FnOnce(&mut Document), theirs: impl FnOnce(&mut Document)) -> Option<(TileDoc, usize)> {
        tile(Sides::new(&edited(|_| {}), &edited(mine), &edited(theirs)))
    }

    fn ids(t: &TileDoc) -> Vec<i64> {
        t.tile.objects.iter().map(|o| o.id).collect()
    }

    #[test]
    fn different_things_on_one_tile_are_both_kept() {
        let (t, overlap) = join(
            |d| {
                add_object(d, K, 3, 5.0, 5.0);
                d.tiles.get_mut(&K).unwrap().tile.objects[0].pos[0] = 11.0;
                d.tiles.get_mut(&K).unwrap().terrain.heights[0] = 1.0;
            },
            |d| {
                d.tiles.get_mut(&K).unwrap().tile.objects.remove(1);
                add_object(d, K, 4, 6.0, 6.0);
                d.tiles.get_mut(&K).unwrap().terrain.heights[1] = 2.0;
            },
        )
        .unwrap();
        assert_eq!((ids(&t), overlap), (vec![1, 4, 3], 0));
        assert_eq!(t.tile.objects[0].pos[0], 11.0);
        assert_eq!(t.terrain.heights[..3], [1.0, 2.0, 0.0]);
    }

    #[test]
    fn one_thing_changed_by_both_is_not_joined() {
        let moved = |x: f64| move |d: &mut Document| d.tiles.get_mut(&K).unwrap().tile.objects[0].pos[0] = x;
        assert!(join(moved(1.0), moved(2.0)).is_none());
        // the same change twice is one change
        assert_eq!(join(moved(1.0), moved(1.0)).unwrap().0.tile.objects[0].pos[0], 1.0);
        // moved by one, taken away by the other: either way round
        let gone = |d: &mut Document| drop(d.tiles.get_mut(&K).unwrap().tile.objects.remove(0));
        assert!(join(moved(1.0), gone).is_none());
        assert!(join(gone, moved(1.0)).is_none());
        assert_eq!(ids(&join(gone, gone).unwrap().0), vec![2]);
    }

    #[test]
    fn the_same_point_of_the_ground_stays_theirs_and_is_counted() {
        let raise = |i: usize, h: f32| move |d: &mut Document| d.tiles.get_mut(&K).unwrap().terrain.heights[i] = h;
        let (t, overlap) = join(
            |d| {
                raise(0, 1.0)(d);
                raise(5, 1.0)(d);
            },
            raise(0, 2.0),
        )
        .unwrap();
        assert_eq!((t.terrain.heights[0], t.terrain.heights[5], overlap), (2.0, 1.0, 1));
    }

    #[test]
    fn paint_on_a_layer_new_to_the_tile_is_joined() {
        let paint = |i: usize, v: u8| {
            move |d: &mut Document| {
                let t = d.tiles.get_mut(&K).unwrap();
                t.masks = vec![None, Some(vec![0; 64])];
                t.masks[1].as_mut().unwrap()[i] = v;
            }
        };
        let mut b = edited(|_| {});
        b.masks = vec![None, None];
        let (t, overlap) = tile(Sides::new(&b, &edited(paint(1, 9)), &edited(paint(2, 7)))).unwrap();
        let m = t.masks[1].as_ref().unwrap();
        assert_eq!((m[1], m[2], overlap), (9, 7, 0));
        assert!(t.masks[0].is_none());
    }

    #[test]
    fn what_stands_along_a_road_stays_on_it_when_the_other_takes_a_road_away() {
        let lamp = |d: &mut Document| {
            let a = SplineAttachment { id: 20, file: "lamp.sco".into(), spline_index: 1, ..Default::default() };
            d.tiles.get_mut(&K).unwrap().tile.spline_attachments.push(a);
        };
        let without = |i: usize| move |d: &mut Document| drop(d.tiles.get_mut(&K).unwrap().tile.splines.remove(i));
        // (the first road goes: the second is the first now)
        let (t, _) = join(lamp, without(0)).unwrap();
        assert_eq!((t.tile.splines.len(), t.tile.splines[0].id, t.tile.spline_attachments[0].spline_index), (1, 11, 0));
        // the road the lamp stands on goes
        assert!(join(lamp, without(1)).is_none());
    }

    #[test]
    fn a_road_gone_on_from_at_both_ends_keeps_both_links() {
        let link = |prev: i64, next: i64| {
            move |d: &mut Document| {
                let s = &mut d.tiles.get_mut(&K).unwrap().tile.splines[0];
                (s.prev_id, s.next_id) = (prev, next);
            }
        };
        let (t, _) = join(link(70, 0), link(0, 80)).unwrap();
        assert_eq!((t.tile.splines[0].prev_id, t.tile.splines[0].next_id), (70, 80));
        // both on the same end: only one can be there
        assert!(join(link(0, 71), link(0, 80)).is_none());
    }

    #[test]
    fn two_new_tiles_and_a_new_name_come_together() {
        let b = flat_map(1);
        let with = |k: TileKey| {
            let mut d = flat_map(1);
            d.global.raw_tiles.push(k);
            d.global.tiles.push(omsi_map::MapTileRef { x: k.0, y: k.1, file: format!("tile_{}_{}.map", k.0, k.1), index: 1 });
            d.order.push(k);
            d
        };
        let (mut m, t) = (with((5, 5)), with((6, 6)));
        m.global.friendly_name = "Ours".into();
        let g = global(Sides::new(&b.global, &m.global, &t.global)).unwrap();
        assert_eq!(g.friendly_name, "Ours");
        let keys: Vec<_> = g.tiles.iter().map(|t| (t.x, t.y)).collect();
        assert!(keys.contains(&(5, 5)) && keys.contains(&(6, 6)), "{keys:?}");
        assert_eq!(order(Sides::new(&b.order, &m.order, &t.order)).unwrap().len(), b.order.len() + 2);
        // two names for one map
        let mut other = t;
        other.global.friendly_name = "Theirs".into();
        assert!(global(Sides::new(&b.global, &m.global, &other.global)).is_none());
    }
}
