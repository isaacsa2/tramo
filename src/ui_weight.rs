//! What makes a map heavy: its objects' models by the triangles they put on the whole map and
//! the size of their textures, and its tiles by the triangles on each. A click goes there.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

use egui::RichText;
use glam::DVec2;

use crate::assets::Assets;
use crate::doc::{tile_origin, tile_size, Document, TileKey};
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::theme::pal;

/// Models asked for at a time: a big map has thousands.
const ASK: usize = 24;
/// Rows shown of each list.
const ROWS: usize = 60;

#[derive(Default)]
struct Kind {
    count: usize,
    /// Where one of them stands.
    at: DVec2,
    /// Triangles of one, once its model is read (None within: it could not be).
    model: Option<Option<(usize, u64)>>,
}

#[derive(Default)]
pub struct Weight {
    pub open: bool,
    dir: Option<PathBuf>,
    kinds: BTreeMap<String, Kind>,
    on: HashMap<TileKey, HashMap<String, usize>>,
    tiles: bool,
    /// The size of each texture file, asked once.
    files: HashMap<PathBuf, u64>,
}

/// The triangles and texture bytes of a model.
fn weigh(m: &crate::assets::ObjectModel, files: &mut HashMap<PathBuf, u64>) -> (usize, u64) {
    // (a tree of cards is two crossed ones)
    let triangles = m.parts.iter().map(|p| p.mesh.indices.len() / 3).sum::<usize>() + if m.tree.is_some() { 4 } else { 0 };
    let used: HashSet<&PathBuf> = m.parts.iter().flat_map(|p| p.materials.iter().filter_map(|m| m.texture.as_ref())).collect();
    let bytes = used.into_iter().map(|t| *files.entry(t.clone()).or_insert_with(|| std::fs::metadata(t).map_or(0, |m| m.len()))).sum();
    (triangles, bytes)
}

/// 1234567 as "1.2 M".
fn short(n: usize) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{} k", n / 1000),
        _ => format!("{:.1} M", n as f64 / 1e6),
    }
}

impl Weight {
    fn count(&mut self, doc: &Document) {
        let known: HashMap<String, _> = std::mem::take(&mut self.kinds).into_iter().map(|(k, v)| (k, v.model)).collect();
        self.on.clear();
        for (k, t) in &doc.tiles {
            for o in t.tile.objects.iter().chain(&t.tile.attach_objects) {
                let rel = o.file.to_lowercase();
                let kind = self.kinds.entry(rel.clone()).or_insert_with(|| Kind { at: doc.object_world(*k, o, true).truncate(), ..Default::default() });
                kind.count += 1;
                *self.on.entry(*k).or_default().entry(rel).or_insert(0) += 1;
            }
        }
        for (rel, kind) in &mut self.kinds {
            kind.model = known.get(rel).cloned().flatten();
        }
    }

    /// Models read since; true while some are still to come.
    fn read(&mut self, assets: &mut Assets) -> bool {
        let mut asked = 0;
        for (rel, kind) in self.kinds.iter_mut().filter(|(_, k)| k.model.is_none()) {
            match assets.object(rel) {
                Some(m) => kind.model = Some(Some(weigh(&m, &mut self.files))),
                None if assets.object_failed(rel) => kind.model = Some(None),
                None => {
                    asked += 1;
                    if asked >= ASK {
                        break;
                    }
                }
            }
        }
        asked > 0
    }

    fn triangles(&self, rel: &str) -> usize {
        self.kinds.get(rel).and_then(|k| k.model.flatten()).map_or(0, |m| m.0)
    }

    /// The kinds by what they put on the map: (file, how many, triangles of one, texture bytes).
    fn heaviest(&self) -> Vec<(&str, usize, usize, u64)> {
        let mut v: Vec<_> = self.kinds.iter().filter_map(|(r, k)| k.model.flatten().map(|m| (r.as_str(), k.count, m.0, m.1))).collect();
        v.sort_by_key(|x| (std::cmp::Reverse(x.1 * x.2), std::cmp::Reverse(x.3)));
        v
    }

    fn by_tile(&self) -> Vec<(TileKey, usize, usize)> {
        let mut v: Vec<_> = self.on.iter().map(|(k, on)| (*k, on.values().sum(), on.iter().map(|(r, n)| n * self.triangles(r)).sum())).collect();
        v.sort_by_key(|x| (std::cmp::Reverse(x.2), x.0));
        v
    }

    /// The window; gives back the place to look at.
    pub fn window(&mut self, ctx: &egui::Context, doc: Option<&Document>, assets: &mut Assets) -> Option<DVec2> {
        let doc = doc.filter(|_| self.open)?;
        if self.dir.as_ref() != Some(&doc.dir) || self.kinds.is_empty() {
            if self.dir.as_ref() != Some(&doc.dir) {
                *self = Weight { open: true, dir: Some(doc.dir.clone()), ..Default::default() };
            }
            self.count(doc);
        }
        let reading = self.read(assets);
        if reading {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        let (mut open, mut again, mut go) = (true, false, None);
        egui::Window::new(icons::labelled(Icon::Tiles, tr("Weight of the map"))).id(egui::Id::new("map weight")).open(&mut open).default_pos([360.0, 120.0]).default_width(460.0).show(ctx, |ui| {
            let mut tiles = self.tiles;
            let list = self.heaviest();
            let all: usize = list.iter().map(|x| x.1 * x.2).sum();
            let known = self.kinds.values().filter(|k| k.model.is_some()).count();
            ui.label(RichText::new(format!("{} {} · {} {} · {} {}", self.kinds.values().map(|k| k.count).sum::<usize>(), tr("objects"), self.kinds.len(), tr("kinds"), short(all), tr("triangles"))).strong());
            ui.label(RichText::new(tr("What the game has to draw most of: many of one heavy model cost more than one of each. A lighter model or fewer of them near each other help the frame rate.")).small().color(pal().text_dim));
            if reading {
                ui.add(egui::ProgressBar::new(known as f32 / self.kinds.len().max(1) as f32).text(tr("Reading the models…")));
            }
            ui.horizontal(|ui| {
                ui.selectable_value(&mut tiles, false, tr("By object"));
                ui.selectable_value(&mut tiles, true, tr("By tile"));
                again = ui.button(icons::labelled(Icon::Restart, tr("Count again"))).clicked();
            });
            ui.separator();
            let share = |n: usize| format!("{:.0} %", n as f64 * 100.0 / all.max(1) as f64);
            egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                egui::Grid::new("weight rows").striped(true).num_columns(6).show(ui, |ui| {
                    if tiles {
                        for (k, objects, n) in self.by_tile().into_iter().take(ROWS) {
                            if icons::small(ui, Icon::Focus, tr("Look at it")).clicked() {
                                go = Some(tile_origin(k) + DVec2::splat(tile_size() / 2.0));
                            }
                            ui.label(format!("{} {}, {}", tr("Tile"), k.0, k.1));
                            ui.label(format!("{objects} {}", tr("objects")));
                            ui.label(format!("{} {}", short(n), tr("triangles")));
                            ui.label(share(n));
                            ui.end_row();
                        }
                        return;
                    }
                    for h in ["", tr("Object"), tr("Count"), tr("Triangles"), tr("On the map"), tr("Textures")] {
                        ui.label(RichText::new(h).small().color(pal().text_dim));
                    }
                    ui.end_row();
                    for (rel, count, one, bytes) in list.iter().take(ROWS) {
                        if icons::small(ui, Icon::Focus, tr("Look at one of them")).clicked() {
                            go = self.kinds.get(*rel).map(|k| k.at);
                        }
                        let name = rel.rsplit(['\\', '/']).next().unwrap_or(rel).trim_end_matches(".sco");
                        // (whole up to a length: a column that truncates shrinks to nothing)
                        let shown = if name.chars().count() > 26 { name.chars().take(25).chain(['…']).collect() } else { name.to_string() };
                        ui.label(shown).on_hover_text(*rel);
                        ui.label(count.to_string());
                        ui.label(short(*one));
                        ui.label(format!("{} · {}", short(count * one), share(count * one)));
                        ui.label(format!("{:.1} MB", *bytes as f64 / 1e6));
                        ui.end_row();
                    }
                });
            });
            self.tiles = tiles;
        });
        self.open = open;
        if again {
            self.count(doc);
        }
        go
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_light_ones_can_outweigh_one_heavy_one() {
        let kind = |count, one| Kind { count, model: Some(Some((one, 0))), ..Default::default() };
        let mut w = Weight::default();
        w.kinds = [("tower".to_string(), kind(1, 90_000)), ("tree".to_string(), kind(400, 300)), ("gone".to_string(), Kind { count: 3, model: Some(None), ..Default::default() })].into();
        assert_eq!(w.heaviest().iter().map(|x| x.0).collect::<Vec<_>>(), ["tree", "tower"]);
        w.on = [((0, 0), [("tower".to_string(), 1), ("gone".to_string(), 3)].into()), ((1, 0), [("tree".to_string(), 400)].into())].into();
        assert_eq!(w.by_tile(), [((1, 0), 400, 120_000), ((0, 0), 4, 90_000)]);
        assert_eq!((short(950), short(120_000), short(2_340_000)), ("950".into(), "120 k".into(), "2.3 M".into()));
    }
}
