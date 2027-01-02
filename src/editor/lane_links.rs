//! The lanes of the junction shown in the properties, for its lane connector: read at the tick,
//! which has the roads' models (the properties ask for them as they are drawn).

use super::*;

impl Editor {
    /// The lanes of the junction the properties asked for at their last frame (none asked:
    /// forgotten).
    pub(super) fn lane_links_tick(&mut self, assets: &mut Assets) {
        let Some((k, id)) = self.lane_links.want.take().or(self.plate_for_lanes()) else {
            self.lane_links.view = None;
            self.lane_links.map_pick = None;
            return;
        };
        let opts = self.options_of_junction(k, id).unwrap_or_default();
        let arms = self.junction_road_arms(k, id);
        let view = self.doc.as_ref().and_then(|d| crate::junction::lane_view(d, assets, &arms, &opts));
        self.lane_links.view = view.map(|v| (id, v));
    }

    /// The junction of Tramo's whose lanes are shown on the map to be joined there: the one
    /// thing selected, with the Select tool and nothing taken hold of.
    pub fn plate_for_lanes(&self) -> Option<(TileKey, i64)> {
        let Some(Sel::Object(k, id)) = self.selected else { return None };
        let busy = self.lane_links.not_on_map || self.tool != Tool::Select || !self.also.is_empty() || self.crossing_hold || self.pick_mode || self.grab.is_some() || self.rot.is_some() || self.vertex_snap.is_some() || self.edge_snap.is_some();
        (!busy && self.doc.as_ref()?.object(k, id).is_some_and(|o| is_own_junction(&o.file))).then_some((k, id))
    }

    /// The options one of Tramo's junctions was made with (read from its file once).
    pub fn options_of_junction(&mut self, k: TileKey, id: i64) -> Option<crate::junction::Options> {
        if let Some(o) = self.junction_options.get(&id) {
            return Some(o.clone());
        }
        let file = &self.doc.as_ref()?.object(k, id).filter(|o| is_own_junction(&o.file))?.file;
        let o = self.content_dir.as_ref().map(|c| crate::junction::Options::read(&omsi_cfg::resolve_path(c, file))).unwrap_or_default();
        self.junction_options.insert(id, o.clone());
        Some(o)
    }

    /// The roads a junction holds, by the ends at its helper points (its known helpers).
    fn junction_road_arms(&self, k: TileKey, id: i64) -> Vec<crate::junction::Arm> {
        let Some(doc) = self.doc.as_ref() else { return Vec::new() };
        let Some(o) = doc.object(k, id) else { return Vec::new() };
        let Some((abs, h)) = self.known_helpers.get(&o.file.to_lowercase()) else { return Vec::new() };
        let mut arms: Vec<crate::junction::Arm> = Vec::new();
        for a in selection::arms_of(doc, &selection::helper_points(doc, k, id, *abs, h)) {
            if let Some((ak, sid, at_end)) = selection::free_end_at(doc, a.pos.truncate()) {
                if !arms.iter().any(|x| x.id == sid && x.at_end == at_end) {
                    arms.push(crate::junction::Arm { key: ak, id: sid, at_end });
                }
            }
        }
        arms
    }
}
