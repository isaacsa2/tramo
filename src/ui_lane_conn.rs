//! The lane connector in a junction's properties: which lane coming in leads to which lane going
//! out (turning lanes). The junction is drawn from above with its lanes' ends at its edge; a
//! click on a lane coming in and then on one going out puts the way between them in, or takes
//! it away, and the plate is made again with its paths and arrows (one undo step each).

use egui::{Color32, Pos2, RichText, Sense, Stroke, Vec2};
use glam::DVec2;

use crate::doc::TileKey;
use crate::editor::Editor;
use crate::i18n::tr;
use crate::icons::{self, Icon};
use crate::junction::{lane_curve, LaneView, Link, Options};
use crate::roads;
use crate::theme::pal;

/// The lanes of the junction the properties show, read by the editor at its tick.
#[derive(Default)]
pub struct Lanes {
    /// The junction the properties asked for at their last frame (tile, IDCode).
    pub want: Option<(TileKey, i64)>,
    /// Its lanes as last read (its IDCode).
    pub view: Option<(i64, LaneView)>,
    /// They are not to be joined on the map itself (the switch in the properties).
    pub not_on_map: bool,
    /// The lane coming in picked on the map: its arm's heading, and which of the arm's.
    pub map_pick: Option<(f64, usize)>,
}

/// The lane picked, by its arm's heading (the plate is made again under a new IDCode with each
/// change, and the next way from the same lane is a click away).
fn picked_in(view: &LaneView, pick: Option<(f64, usize)>) -> Option<(usize, usize)> {
    let (h, lane) = pick?;
    let i = view.arms.iter().position(|a| (roads::norm_deg(a.out - h + 180.0) - 180.0).abs() < 1.0)?;
    (lane < view.arms[i].ins.len()).then_some((i, lane))
}

/// What a click does, on the lane coming in `on.0` or going out `on.1`: a lane coming in is
/// picked (again: let go), a lane going out joined to the one picked or let go of it, anywhere
/// else the pick let go. The pick, and the ways where they change.
fn click(view: &LaneView, chosen: Option<&[Link]>, pick: Option<(f64, usize)>, on: (Option<(usize, usize)>, Option<(usize, usize)>)) -> (Option<(f64, usize)>, Option<Vec<Link>>) {
    let picked = picked_in(view, pick);
    match (on.0, on.1, picked) {
        (Some(x), _, _) => (if picked == Some(x) { None } else { Some((view.arms[x.0].out, x.1)) }, None),
        (None, Some((j, lane_out)), Some((i, lane_in))) => (pick, (i != j).then(|| view.toggle(chosen, i, lane_in, j, lane_out))),
        _ => (None, None),
    }
}

/// The lane's end nearest `at`, within reach, of those coming in and those going out.
fn ends_at(view: &LaneView, at: Pos2, place: impl Fn(usize, DVec2) -> Option<Pos2>) -> (Option<(usize, usize)>, Option<(usize, usize)>) {
    let nearest = |incoming: bool| {
        let mut best: Option<(f32, usize, usize)> = None;
        for (i, a) in view.arms.iter().enumerate() {
            for (lane, (p, _)) in (if incoming { &a.ins } else { &a.outs }).iter().enumerate() {
                let Some(d) = place(i, *p).map(|q| q.distance(at)) else { continue };
                if d <= GRAB && best.is_none_or(|b| d < b.0) {
                    best = Some((d, i, lane));
                }
            }
        }
        best
    };
    // (seen from afar the two lie close: the nearer one is meant)
    let (i, o) = (nearest(true), nearest(false));
    let first = match (i, o) {
        (Some(a), Some(b)) => a.0 <= b.0,
        _ => i.is_some(),
    };
    let of = |x: Option<(f32, usize, usize)>, on: bool| x.filter(|_| on).map(|x| (x.1, x.2));
    (of(i, first), of(o, !first))
}

/// The junction whose lanes are joined on the map: the selected one of Tramo's, with the Select
/// tool at hand; its lanes, and the height of each arm's end.
fn on_map(ed: &Editor) -> Option<(TileKey, i64, &LaneView, Vec<f64>)> {
    let (k, id) = ed.plate_for_lanes()?;
    let view = ed.lane_links.view.as_ref().filter(|v| v.0 == id).map(|v| &v.1)?;
    if view.arms.len() < 3 {
        return None;
    }
    let nodes = ed.junction_nodes();
    let z = |a: &crate::junction::ArmView| nodes.iter().map(|n| n.pos).min_by(|p, q| (p.truncate() - a.end).length().total_cmp(&(q.truncate() - a.end).length())).map(|p| p.z + 0.15);
    let heights = view.arms.iter().map(z).collect::<Option<Vec<_>>>()?;
    Some((k, id, view, heights))
}

/// A press in the view at `mouse`: on a lane's end of the selected junction it is that lane's
/// (true), as in the connector of the properties.
pub fn press_on_map(ed: &mut Editor, cam: &crate::camera::Camera, rect: egui::Rect, mouse: (f32, f32)) -> bool {
    let Some((k, id, view, z)) = on_map(ed) else { return false };
    let at = Pos2::new(mouse.0, mouse.1);
    let place = |i: usize, p: DVec2| cam.project(p.extend(z[i]), rect.width(), rect.height()).map(|(x, y)| rect.min + Vec2::new(x, y));
    let on = ends_at(view, at, place);
    // (the numbered handle in the middle of an arm moves the arm)
    let Some((i, p)) = on.0.map(|(i, l)| (i, view.arms[i].ins[l].0)).or(on.1.map(|(i, l)| (i, view.arms[i].outs[l].0))) else { return false };
    let far = |q: DVec2| place(i, q).map_or(f32::MAX, |q| q.distance(at));
    if far(view.arms[i].end) < far(p) {
        return false;
    }
    let view = view.clone();
    let Some(mut opts) = ed.options_of_junction(k, id) else { return false };
    let (pick, ways) = click(&view, opts.lanes.as_deref(), ed.lane_links.map_pick, on);
    ed.lane_links.map_pick = pick;
    if let Some(w) = ways {
        opts.lanes = Some(w);
        ed.set_junction_options(id, opts);
    } else if pick.is_some() {
        ed.toast(tr("Now click the lanes it leads to (the rings); again takes a way away"));
    }
    true
}

/// The lanes of the selected junction and the ways through it, over the map.
pub fn paint_on_map(ctx: &egui::Context, ed: &Editor, cam: &crate::camera::Camera, rect: egui::Rect) {
    let Some((_, id, view, z)) = on_map(ed) else { return };
    let chosen = ed.junction_options.get(&id).and_then(|o| o.lanes.clone());
    let ways = view.ways(chosen.as_deref());
    let nowhere = view.stopping(&ways);
    let picked = picked_in(view, ed.lane_links.map_pick);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Background, egui::Id::new("lanes on the map"))).with_clip_rect(rect);
    let place = |p: DVec2, z: f64| cam.project(p.extend(z), rect.width(), rect.height()).map(|(x, y)| rect.min + Vec2::new(x, y));
    for &(i, lane_in, j, lane_out) in &ways {
        let mine = picked == Some((i, lane_in));
        let curve = lane_curve(view.arms[i].ins[lane_in], view.arms[j].outs[lane_out]);
        let n = curve.len().max(2) as f64 - 1.0;
        let Some(pts) = curve.iter().enumerate().map(|(t, p)| place(*p, z[i] + (z[j] - z[i]) * t as f64 / n)).collect::<Option<Vec<Pos2>>>() else { continue };
        let colour = if mine { PICKED } else { Color32::from_white_alpha(if picked.is_some() { 50 } else { 130 }) };
        if let [.., a, b] = pts.as_slice() {
            let d = (*b - *a).normalized();
            let side = Vec2::new(-d.y, d.x);
            painter.add(egui::Shape::convex_polygon(vec![*b + d * 2.0, *b - d * 9.0 + side * 5.0, *b - d * 9.0 - side * 5.0], colour, Stroke::NONE));
        }
        painter.add(egui::Shape::line(pts, Stroke::new(if mine { 3.5 } else { 2.0 }, colour)));
    }
    for (i, a) in view.arms.iter().enumerate() {
        for (lane, (p, _)) in a.ins.iter().enumerate() {
            let Some(q) = place(*p, z[i]) else { continue };
            let c = if picked == Some((i, lane)) { PICKED } else if nowhere.contains(&(i, lane)) { NOWHERE } else { COMING };
            painter.circle(q, if picked == Some((i, lane)) { 7.5 } else { 6.0 }, c, Stroke::new(1.0, Color32::BLACK));
        }
        for (lane, (p, _)) in a.outs.iter().enumerate() {
            let Some(q) = place(*p, z[i]) else { continue };
            let joined = picked.is_some_and(|(pi, pl)| ways.contains(&(pi, pl, i, lane)));
            painter.circle(q, 6.0, if joined { GOING } else { Color32::from_black_alpha(90) }, Stroke::new(2.2, GOING));
        }
    }
}

// (drawn on the editor's dark map colour, as the crossing editor draws its lanes)
const COMING: Color32 = Color32::from_rgb(232, 190, 96);
const GOING: Color32 = Color32::from_rgb(104, 184, 224);
const PICKED: Color32 = Color32::from_rgb(255, 148, 40);
const NOWHERE: Color32 = Color32::from_rgb(232, 84, 72);

/// How near a click must be to a lane's end to take it (pixels).
const GRAB: f32 = 9.0;
/// How far the roads are drawn out beyond the junction (m).
const ROAD_OUT: f64 = 6.0;

/// The lane connector, inside the junction's section: the ways chosen go into `new`, and
/// `apply` is set when they change.
pub fn section(ui: &mut egui::Ui, ed: &mut Editor, k: TileKey, id: i64, new: &mut Options, apply: &mut bool) {
    ed.lane_links.want = Some((k, id));
    let Some(view) = ed.lane_links.view.as_ref().filter(|v| v.0 == id).map(|v| v.1.clone()) else {
        // (read at the next tick)
        ui.ctx().request_repaint();
        return;
    };
    if view.arms.len() < 3 || view.arms.iter().all(|a| a.ins.is_empty()) {
        return;
    }
    ui.add_space(4.0);
    ui.label(RichText::new(tr("Lanes through the junction")).strong());
    let ways = view.ways(new.lanes.as_deref());
    let nowhere = view.stopping(&ways);
    let key = egui::Id::new("lane connector pick");
    let mut pick: Option<(f64, usize)> = ui.data_mut(|d| d.get_temp::<Option<(f64, usize)>>(key)).flatten();
    let picked = picked_in(&view, pick);

    // the drawing: the roads, the plate between them, the lanes' ends and the ways joining them
    let w = ui.available_width().clamp(160.0, 320.0);
    let (resp, painter) = ui.allocate_painter(Vec2::new(w, w * 0.85), Sense::click());
    let rect = resp.rect;
    let mid = view.arms.iter().map(|a| a.end).sum::<DVec2>() / view.arms.len() as f64;
    let mut far = 1.0f64;
    for a in &view.arms {
        let reach = (a.end - mid).length() + ROAD_OUT + a.right_w.max(a.left_w);
        far = far.max(reach);
    }
    let scale = (rect.width().min(rect.height()) as f64 * 0.5 - 8.0).max(10.0) / far;
    let to_screen = |p: DVec2| Pos2::new(rect.center().x + ((p.x - mid.x) * scale) as f32, rect.center().y - ((p.y - mid.y) * scale) as f32);
    painter.rect_filled(rect, 3.0, pal().view);
    let asphalt = Color32::from_rgba_unmultiplied(190, 196, 190, 40);
    // (the plate: a fan round its middle through each arm's roadway edges)
    let mut ring: Vec<(f64, DVec2)> = Vec::new();
    for a in &view.arms {
        let r = roads::right(a.out);
        for p in [a.end + r * a.right_w, a.end - r * a.left_w] {
            let d = p - mid;
            ring.push((d.y.atan2(d.x), p));
        }
        let d = roads::dir(a.out) * ROAD_OUT;
        let road = vec![to_screen(a.end + r * a.right_w), to_screen(a.end + r * a.right_w + d), to_screen(a.end - r * a.left_w + d), to_screen(a.end - r * a.left_w)];
        painter.add(egui::Shape::convex_polygon(road, asphalt, Stroke::NONE));
    }
    ring.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(to_screen(mid), asphalt);
    for (_, p) in &ring {
        mesh.colored_vertex(to_screen(*p), asphalt);
    }
    let n = ring.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    painter.add(egui::Shape::mesh(mesh));
    // the ways, each with its head where it leaves
    for &(i, lane_in, j, lane_out) in &ways {
        let from_picked = picked == Some((i, lane_in));
        let pts: Vec<Pos2> = lane_curve(view.arms[i].ins[lane_in], view.arms[j].outs[lane_out]).into_iter().map(to_screen).collect();
        let colour = if from_picked { PICKED } else if picked.is_some() { Color32::from_white_alpha(60) } else { Color32::from_white_alpha(160) };
        painter.add(egui::Shape::line(pts.clone(), Stroke::new(if from_picked { 2.2 } else { 1.3 }, colour)));
        if let [.., a, b] = pts.as_slice() {
            let d = (*b - *a).normalized();
            let n = Vec2::new(-d.y, d.x);
            painter.add(egui::Shape::convex_polygon(vec![*b + d * 2.0, *b - d * 6.0 + n * 3.5, *b - d * 6.0 - n * 3.5], colour, Stroke::NONE));
        }
    }
    // the lanes' ends: coming in filled (red where it leads nowhere), going out a ring
    for (i, a) in view.arms.iter().enumerate() {
        for (lane, (p, _)) in a.ins.iter().enumerate() {
            let c = if picked == Some((i, lane)) { PICKED } else if nowhere.contains(&(i, lane)) { NOWHERE } else { COMING };
            painter.circle_filled(to_screen(*p), if picked == Some((i, lane)) { 5.5 } else { 4.5 }, c);
        }
        for (lane, (p, _)) in a.outs.iter().enumerate() {
            let joined = picked.is_some_and(|(pi, pl)| ways.contains(&(pi, pl, i, lane)));
            if joined {
                painter.circle_filled(to_screen(*p), 4.5, GOING);
            } else {
                painter.circle_stroke(to_screen(*p), 4.0, Stroke::new(1.6, GOING));
            }
        }
    }
    if resp.clicked() {
        if let Some(at) = resp.interact_pointer_pos() {
            let (now, ways) = click(&view, new.lanes.as_deref(), pick, ends_at(&view, at, |_, p| Some(to_screen(p))));
            pick = now;
            if ways.is_some() {
                new.lanes = ways;
                *apply = true;
            }
        }
    }
    ui.data_mut(|d| d.insert_temp(key, pick));
    ui.label(RichText::new(tr("Click a lane coming in (a dot), then a lane going out (a ring) to join them, or to take the way between them away. The lanes coming in get painted arrows to match.")).small().color(pal().text_dim));
    let mut on = !ed.lane_links.not_on_map;
    if crate::ui::check(ui, &mut on, tr("Join them on the map too")).on_hover_text(tr("The same dots and rings on the junction itself, to click there")).changed() {
        ed.lane_links.not_on_map = !on;
    }
    if new.lanes.is_none() {
        ui.label(RichText::new(tr("Automatic: each lane leads on as the junction matches them")).small().color(pal().text_dim));
        return;
    }
    if !nowhere.is_empty() {
        ui.label(RichText::new(format!("{} {}", tr("Lanes coming in that lead nowhere:"), nowhere.len())).small().color(pal().warn));
    }
    if ui.button(icons::labelled(Icon::Junction, tr("Reset to automatic"))).clicked() {
        new.lanes = None;
        new.stopping.clear();
        *apply = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::junction::ArmView;

    /// Three roads of a lane each way, to the north, the east and the south.
    fn view() -> LaneView {
        let arm = |out: f64| {
            let (d, r) = (roads::dir(out) * 10.0, roads::right(out) * 2.0);
            ArmView { out, end: d, right_w: 4.0, left_w: 4.0, ins: vec![(d - r, roads::norm_deg(out + 180.0))], outs: vec![(d + r, out)], turning: crate::junction::ArmTurning { lane: Ok(()), median: false } }
        };
        LaneView { arms: vec![arm(0.0), arm(90.0), arm(180.0)], auto: vec![Link { from: 0.0, lane_in: 0, to: 180.0, lane_out: 0 }] }
    }

    #[test]
    fn a_dot_then_a_ring_joins_the_two_and_again_takes_the_way_away() {
        let v = view();
        // (the screen: ten points a metre)
        let screen = |p: DVec2| Pos2::new(p.x as f32 * 10.0, -p.y as f32 * 10.0);
        let at = |p: DVec2| ends_at(&v, screen(p) + Vec2::new(3.0, 2.0), |_, p| Some(screen(p)));
        let (north_in, east_out) = (at(v.arms[0].ins[0].0), at(v.arms[1].outs[0].0));
        assert_eq!((north_in, east_out), ((Some((0, 0)), None), (None, Some((1, 0)))));
        assert_eq!(at(DVec2::ZERO), (None, None));
        // a ring with no dot picked does nothing
        assert_eq!(click(&v, None, None, east_out), (None, None));
        let (pick, ways) = click(&v, None, None, north_in);
        assert!(pick.is_some() && ways.is_none());
        let (still, ways) = click(&v, None, pick, east_out);
        assert_eq!(still, pick, "the next ring is a click away");
        let ways = ways.unwrap();
        assert_eq!(v.ways(Some(&ways)), vec![(0, 0, 1, 0), (0, 0, 2, 0)], "beside the way it had by itself");
        let (_, ways) = click(&v, Some(&ways), pick, east_out);
        assert_eq!(v.ways(ways.as_deref()), vec![(0, 0, 2, 0)]);
        // the same dot again, or beside them all, lets it go
        assert_eq!(click(&v, None, pick, north_in).0, None);
        assert_eq!(click(&v, None, pick, (None, None)).0, None);
    }

    /// Seen from afar a lane coming in and one going out lie close: the nearer is meant.
    #[test]
    fn the_nearer_of_two_ends_is_taken() {
        let v = view();
        let screen = |p: DVec2| Pos2::new(p.x as f32 * 2.0, -p.y as f32 * 2.0);
        let out = v.arms[0].outs[0].0;
        assert_eq!(ends_at(&v, screen(out), |_, p| Some(screen(p))), (None, Some((0, 0))));
    }
}
