//! The panel beside the views: the settings of what is picked (an arm and its road type,
//! a lane and its arrows, a corner, an island, a crossing, a way through), or of the whole
//! junction when nothing is.

use egui::{Grid, RichText};

use super::edit::{self, Item};
use super::{lanes_pick, spread, ComplexJunctions};
use crate::assets::Assets;
use crate::cjunction::geom::Plan;
use crate::cjunction::{arrow, Control, Free, Junction, LaneKind, Profile, Stage, Way};
use crate::editor::Editor;
use crate::i18n::{tr, trc};
use crate::icons::{self, Icon};
use crate::library::{Category, Kind, Library};
use crate::roads;
use crate::theme::pal;
use crate::ui::{check, section, Action};

fn num(ui: &mut egui::Ui, v: &mut f64, speed: f64, range: std::ops::RangeInclusive<f64>, suffix: &str, hint: &str) -> egui::Response {
    ui.add(egui::DragValue::new(v).speed(speed).range(range).max_decimals(2).suffix(suffix)).on_hover_text(hint)
}

/// A number that may be left to the editor: a tick for "as given", the number otherwise.
#[allow(clippy::too_many_arguments)]
fn auto_num(ui: &mut egui::Ui, v: &mut Option<f64>, now: f64, speed: f64, range: std::ops::RangeInclusive<f64>, suffix: &str, auto_text: &str, hint: &str) {
    ui.horizontal(|ui| {
        let mut auto = v.is_none();
        if check(ui, &mut auto, auto_text).on_hover_text(hint).changed() {
            *v = if auto { None } else { Some(now) };
        }
        match v {
            Some(x) => {
                num(ui, x, speed, range, suffix, hint);
            }
            None => {
                ui.label(RichText::new(format!("{now:.1}{suffix}")).color(pal().text_dim));
            }
        }
    });
}

pub(crate) fn panel(cj: &mut ComplexJunctions, ui: &mut egui::Ui, ed: &Editor, plan: &Plan, lib: &Library, assets: &mut Assets, actions: &mut Vec<Action>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let first = cj.sel.iter().next().copied();
    let kinds = cj.sel.iter().map(std::mem::discriminant).collect::<std::collections::HashSet<_>>().len();
    if cj.sel.len() > 1 && kinds > 1 {
        section(ui, Icon::SelectAll, tr("Picked"));
        ui.label(format!("{} {}", cj.sel.len(), tr("things picked: Del deletes them, Ctrl+D duplicates, M mirrors")));
        ui.add_space(6.0);
    }
    match first {
        None => junction(cj, ui, ed, plan, lib),
        Some(Item::Arm(a)) => arm(cj, ui, a, plan, lib, assets, actions),
        Some(Item::Lane(a, l)) => lane(cj, ui, a, l, plan),
        Some(Item::Corner(a)) => corner(cj, ui, a, plan),
        Some(Item::Crosswalk(a)) | Some(Item::Stop(a)) => markings(cj, ui, a, plan),
        Some(Item::Island(i)) | Some(Item::IslandPt(i, _)) => island(cj, ui, i),
        Some(Item::Crossing(c)) => crossing(cj, ui, c),
        Some(Item::Link(k)) => link(cj, ui, k, plan),
    }
    ui.add_space(8.0);
    ui.label(RichText::new(tr("In the plan: blue lanes come in, orange ones go out; white ways go straight on, blue ones turn left, green ones right, pink ones were added. Yellow handles drag; drag an arm's end to turn and lengthen it.")).small().color(pal().text_dim));
}

/// The arm's name in the panel: its number round.
fn arm_name(cj: &ComplexJunctions, a: u32) -> String {
    let i = cj.draft.as_ref().and_then(|d| d.junction.arm_at(a)).map(|i| i + 1).unwrap_or(0);
    format!("{} {i}", tr("Arm"))
}

fn junction(cj: &mut ComplexJunctions, ui: &mut egui::Ui, ed: &Editor, plan: &Plan, lib: &Library) {
    let _ = ed;
    section(ui, Icon::Junction, tr("The junction"));
    let Some(d) = cj.draft.as_mut() else { return };
    ui.horizontal(|ui| {
        ui.label(tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut d.junction.name).hint_text(tr("name it to save it")).desired_width(f32::INFINITY)).on_hover_text(tr("The name it is saved under and shows by in the objects' catalogue"));
    });
    let mut pick = None;
    for (i, a) in d.junction.arms.iter().enumerate() {
        let name = lib.find(&a.road).map(|x| x.name.clone()).unwrap_or_else(|| if a.road.is_empty() { tr("no road type").to_string() } else { a.road.clone() });
        let lanes = plan.arms.get(i).map(|p| p.gate.len()).unwrap_or(0);
        let joined = d.links.get(i).copied().flatten().is_some();
        let text = format!("{}  {:>3.0}°  {name}  · {lanes} {}{}", i + 1, a.heading, trc("after a number", "lanes"), if joined { tr(" · road") } else { "" });
        if ui.selectable_label(false, text).on_hover_text(tr("Pick this arm to set it")).clicked() {
            pick = Some(a.id);
        }
    }
    if let Some(a) = pick {
        cj.sel = edit::Selection::from([Item::Arm(a)]);
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(icons::labelled(Icon::Add, tr("Add an arm"))).on_hover_text(tr("A new arm halfway round the widest gap, of its neighbour's road type")).clicked() {
            d.add_arm();
        }
        let free = d.links.iter().filter(|l| l.is_none()).count();
        if ui.add_enabled(free >= 2, egui::Button::new(icons::labelled(Icon::Spread, tr("Spread evenly")))).on_hover_text(tr("The arms not joined to roads on the map spread evenly over the room the others leave")).clicked() {
            spread(d);
        }
    });
    let unjoined: Vec<usize> = (0..d.junction.arms.len()).filter(|i| d.links.get(*i).copied().flatten().is_none()).collect();
    ui.horizontal(|ui| {
        ui.label(tr("Turn it"));
        for (step, label) in [(-15.0, "−15°"), (-1.0, "−1°"), (1.0, "+1°"), (15.0, "+15°")] {
            if ui.add_enabled(!unjoined.is_empty(), egui::Button::new(label).small()).on_hover_text(tr("Turn the arms not joined to roads on the map round the centre")).clicked() {
                for i in &unjoined {
                    d.junction.arms[*i].heading = roads::norm_deg(d.junction.arms[*i].heading + step);
                }
                d.junction.islands.iter_mut().for_each(|isl| isl.pts.iter_mut().for_each(|p| *p = turn(*p, step)));
                d.junction.crossings.iter_mut().for_each(|c| {
                    c.a = turn(c.a, step);
                    c.b = turn(c.b, step);
                });
            }
        }
    });
    Grid::new("cj all").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Every corner"));
        let mut r = d.junction.arms.first().map(|a| a.corner).unwrap_or(6.0);
        if num(ui, &mut r, 0.1, 0.0..=60.0, " m", tr("Set the kerb's radius of every round corner at once")).changed() {
            d.junction.arms.iter_mut().for_each(|a| a.corner = r);
        }
        ui.end_row();
        ui.label(tr("Zebra crossings"));
        ui.horizontal(|ui| {
            num(ui, &mut d.junction.crosswalk_width, 0.05, 2.0..=8.0, " m", tr("How wide the zebra crossings are along the road (each arm may have its own)"));
            if ui.small_button(tr("All on")).on_hover_text(tr("A zebra crossing on every arm")).clicked() {
                d.junction.arms.iter_mut().for_each(|a| a.crosswalk = true);
            }
            if ui.small_button(tr("All off")).on_hover_text(tr("No zebra crossings over the arms")).clicked() {
                d.junction.arms.iter_mut().for_each(|a| a.crosswalk = false);
            }
        });
        ui.end_row();
        ui.label(tr("Traffic"));
        let mut left = d.junction.left_hand;
        if check(ui, &mut left, tr("Keeps left")).on_hover_text(tr("Which side traffic keeps: the kerb's lane turns toward the kerb. A junction on the map takes the map's")).changed() {
            d.junction.left_hand = left;
        }
        ui.end_row();
    });
    control(ui, &mut d.junction, plan);
    ui.add_space(4.0);
    section(ui, Icon::Texture, tr("Surfaces and kerbs"));
    picture(ui, "cj asphalt", tr("Roadway"), &mut d.junction.asphalt, tr("The roadway's picture: any texture file (copied beside the junction when it is saved); none: the editor's junction asphalt"));
    check(ui, &mut d.junction.dropped_kerbs, tr("Kerbs lowered at crossings")).on_hover_text(tr("Where a zebra crossing meets the footway the kerb comes down nearly to the road, with a ramp either side, for prams and wheelchairs"));
    if d.junction.arms.iter().any(|a| a.profile.lanes.iter().any(|l| l.kind == 2)) {
        check(ui, &mut d.junction.tram_turns, tr("Trams turn too")).on_hover_text(tr("Tram tracks run from every arm with track into every other; off: only straight on"));
    }
    if !d.junction.cut.is_empty() || !d.junction.added.is_empty() || !d.junction.bends.is_empty() {
        let r = ui.button(icons::labelled(Icon::Restart, tr("All ways through as the arrows give")));
        if r.on_hover_text(tr("Forget the ways taken away, added and bent by hand")).clicked() {
            d.junction.cut.clear();
            d.junction.added.clear();
            d.junction.bends.clear();
        }
    }
    ui.add_space(6.0);
    ui.label(RichText::new(tr("Click an arm, a lane, a corner, a crossing, an island or a way through to set it. The tools above draw islands, crossings and ways; Del deletes, Ctrl+D duplicates, M mirrors, Ctrl+Z undoes.")).small().color(pal().text_dim));
}

/// A picture chosen from a file, or none.
fn picture(ui: &mut egui::Ui, id: &str, label: &str, v: &mut Option<String>, hint: &str) {
    ui.horizontal(|ui| {
        ui.label(label);
        let shown = v.as_deref().and_then(|f| std::path::Path::new(f).file_name()).map(|f| f.to_string_lossy().to_string()).unwrap_or_else(|| tr("as given").to_string());
        let r = ui.button(icons::labelled(Icon::Image, &shown)).on_hover_text(hint);
        if r.clicked()
            && let Some(f) = crate::dialogs::FileDialog::new().add_filter(tr("Pictures"), &["dds", "png", "jpg", "jpeg", "bmp", "tga"]).pick_file()
        {
            *v = Some(f.to_string_lossy().to_string());
        }
        if v.is_some() && ui.small_button(Icon::Close.text(13.0)).on_hover_text(tr("Back to the picture given")).clicked() {
            *v = None;
        }
        let _ = id;
    });
}

/// Who goes first: nobody, the main road, or traffic lights and their program.
fn control(ui: &mut egui::Ui, j: &mut Junction, plan: &Plan) {
    ui.add_space(4.0);
    section(ui, Icon::Traffic, tr("Who goes first"));
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut j.control, Control::Open, tr("Nobody")).on_hover_text(tr("No signs or lights: ways that cross block each other, who comes first goes first"));
        ui.selectable_value(&mut j.control, Control::Priority, tr("Main road")).on_hover_text(tr("The arms ticked below are the main road: their traffic goes first, the others give way; turning across gives way to traffic straight on"));
        ui.selectable_value(&mut j.control, Control::Lights, tr("Traffic lights")).on_hover_text(tr("A light for each arm's lanes in, green in the stages below; turning across gives way to traffic straight on. Signal heads placed near the junction take their light from it"));
    });
    let name = |j: &Junction, id: u32| j.arm_at(id).map(|i| format!("{}", i + 1)).unwrap_or_default();
    match j.control {
        Control::Open => {}
        Control::Priority => {
            ui.horizontal_wrapped(|ui| {
                ui.label(tr("Main road:"));
                for a in j.arms.clone() {
                    let mut on = j.major.contains(&a.id);
                    if check(ui, &mut on, format!("{} {}", tr("arm"), name(j, a.id))).on_hover_text(tr("This arm is part of the main road")).changed() {
                        j.major.retain(|x| *x != a.id);
                        if on {
                            j.major.push(a.id);
                        }
                    }
                }
            });
            if j.major.is_empty() {
                ui.label(RichText::new(tr("Tick the arms of the main road")).small().color(pal().warn));
            }
        }
        Control::Lights => {
            let auto = j.stages.is_empty();
            let mut stages = j.stages_now();
            let mut changed = false;
            let mut gone = None;
            for (k, st) in stages.iter_mut().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(format!("{} {}", tr("Stage"), k + 1)).strong());
                    for a in &j.arms {
                        let mut on = st.arms.contains(&a.id);
                        if check(ui, &mut on, name(j, a.id)).on_hover_text(tr("This arm's lanes in have green in this stage")).changed() {
                            st.arms.retain(|x| *x != a.id);
                            if on {
                                st.arms.push(a.id);
                            }
                            changed = true;
                        }
                    }
                    changed |= num(ui, &mut st.secs, 0.5, 3.0..=180.0, " s", tr("How long its green lasts")).changed();
                    if ui.small_button(Icon::Delete.text(13.0)).on_hover_text(tr("Remove this stage")).clicked() {
                        gone = Some(k);
                    }
                });
            }
            if let Some(k) = gone {
                stages.remove(k);
                changed = true;
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(icons::labelled(Icon::Add, tr("Stage"))).on_hover_text(tr("Another stage at the end of the cycle")).clicked() {
                    stages.push(Stage::default());
                    changed = true;
                }
                if !auto && ui.button(icons::labelled(Icon::Restart, tr("Opposite arms together"))).on_hover_text(tr("Back to the program given: arms facing each other green together, every other arm alone")).clicked() {
                    stages.clear();
                    changed = true;
                }
            });
            if changed {
                j.stages = stages;
            }
            Grid::new("cj lights").num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
                ui.label(tr("Yellow"));
                num(ui, &mut j.yellow, 0.1, 0.0..=10.0, " s", tr("How long the yellow shows after green"));
                ui.end_row();
                ui.label(tr("Red all round"));
                num(ui, &mut j.all_red, 0.1, 0.0..=10.0, " s", tr("Between stages, red for everyone so the junction clears (its last second red and yellow for the next)"));
                ui.end_row();
            });
            let cycle: f64 = j.light_phases(plan).first().map(|p| p.iter().map(|x| x.1).sum()).unwrap_or(0.0);
            ui.label(RichText::new(format!("{} {cycle:.0} s", tr("Cycle"))).small().color(pal().text_dim));
            if j.arms.iter().any(|a| !j.stages_now().iter().any(|s| s.arms.contains(&a.id))) {
                ui.label(RichText::new(tr("An arm has green in no stage: its traffic never goes")).small().color(pal().warn));
            }
        }
    }
}

fn turn(p: glam::DVec2, deg: f64) -> glam::DVec2 {
    // (clockwise, as headings go)
    let (s, c) = (-deg.to_radians()).sin_cos();
    glam::DVec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

#[allow(clippy::too_many_arguments)]
fn arm(cj: &mut ComplexJunctions, ui: &mut egui::Ui, a: u32, plan: &Plan, lib: &Library, assets: &mut Assets, actions: &mut Vec<Action>) {
    let title = arm_name(cj, a);
    section(ui, Icon::Arm, &title);
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(i) = d.junction.arm_at(a) else { return };
    let joined = d.links.get(i).copied().flatten().is_some();
    let ap = plan.arms.get(i).cloned().unwrap_or_default();
    let n = d.junction.arms.len();
    ui.horizontal_wrapped(|ui| {
        if ui.add_enabled(n > 2, egui::Button::new(icons::labelled(Icon::Delete, tr("Remove")))).on_hover_text(tr("This arm goes; a road of the map it joined stays as it is")).clicked() {
            edit::delete(d, &edit::Selection::from([Item::Arm(a)]));
            cj.sel.clear();
        }
        if ui.button(icons::labelled(Icon::Duplicate, tr("Duplicate"))).on_hover_text(tr("Another arm like this one, halfway into the wider gap beside it (Ctrl+D)")).clicked() {
            let copies = edit::duplicate(d, &edit::Selection::from([Item::Arm(a)]));
            cj.sel = copies;
        }
    });
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(i) = d.junction.arm_at(a) else { return };
    let arm = &mut d.junction.arms[i];
    ui.small(tr("Drag the square at the road end to move the connection without turning it. Drag the circle to turn."));
    Grid::new("cj arm").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Way out")).on_hover_text(tr("The way the arm leaves the junction, in degrees clockwise from north"));
        ui.horizontal(|ui| {
            let mut h = arm.heading;
            let hint = if joined { tr("Turning an arm joined to a road bends the road's end onto it with a short piece") } else { tr("Drag or type; or drag the arm's end in the plan") };
            if num(ui, &mut h, 0.5, -720.0..=720.0, "°", hint).changed() {
                arm.heading = roads::norm_deg(h);
            }
        });
        ui.end_row();
        ui.label(tr("Off the centre"));
        num(ui, &mut arm.shift, 0.05, -40.0..=40.0, " m", tr("The arm's middle line this far right of the centre (looking out): roads that do not meet at one point"));
        ui.end_row();
        ui.label(tr("Climbs"));
        let mut pc = arm.grade * 100.0;
        if num(ui, &mut pc, 0.1, -15.0..=15.0, " %", tr("How the arm climbs going out from the centre (− falls): arms at different heights. Its end, where the road joins, is that much higher")).changed() {
            arm.grade = pc / 100.0;
        }
        ui.end_row();
        ui.label(tr("Length"));
        auto_num(ui, &mut arm.length, ap.reach, 0.1, 1.0..=300.0, " m", tr("Shortest"), tr("From the centre to the arm's end, where its road joins. It is never shorter than its corners, markings and lanes need"));
        ui.end_row();
        ui.label(tr("Crossing"));
        ui.horizontal(|ui| {
            check(ui, &mut arm.crosswalk, tr("Zebra")).on_hover_text(tr("A zebra crossing over this arm, joining the footways either side (drag it along the arm in the plan)"));
            check(ui, &mut arm.stop_line, tr("Stop line")).on_hover_text(tr("A stop line across the lanes coming in; the ways through begin at it"));
        });
        ui.end_row();
    });
    // the road type: its lanes, roadway and footways
    let p = arm.profile.clone();
    let (li, lo) = p.lane_counts();
    ui.label(RichText::new(format!("{}: {li} {} · {lo} {} · {} {:.1} m · {} {:.1} / {:.1} m", tr("The road"), trc("lanes into a junction", "in"), trc("lanes out of a junction", "out"), tr("roadway"), p.roadway_width(), tr("footways"), p.walk_left, p.walk_right)).small());
    // the lanes by the stop line
    ui.add_space(4.0);
    section(ui, Icon::Road, tr("Lanes at the stop line"));
    let mut pick = None;
    for (g, l) in ap.gate.iter().enumerate() {
        let way = if l.way == Way::In { trc("lanes into a junction", "in") } else { trc("lanes out of a junction", "out") };
        let arrows = if l.way == Way::In { super::view2d::arrows_text(ap.arrows.get(g).copied().unwrap_or(0)) } else { String::new() };
        if ui.selectable_label(false, format!("{}  {way}  {:.2} m  {arrows}", g + 1, l.width)).on_hover_text(tr("Pick this lane to set it")).clicked() {
            pick = Some(l.id);
        }
    }
    ui.horizontal_wrapped(|ui| {
        if ui.button(icons::labelled(Icon::Add, tr("Turn lane across"))).on_hover_text(tr("A lane more coming in, by the middle, for turning across the traffic; the road widens to it over the taper")).clicked() {
            let id = edit::add_turn_lane(&mut d.junction, a, false);
            pick = id;
        }
        if ui.button(icons::labelled(Icon::Add, tr("Turn lane by the kerb"))).on_hover_text(tr("A lane more coming in, by the kerb, for turning toward it")).clicked() {
            let id = edit::add_turn_lane(&mut d.junction, a, true);
            pick = id;
        }
    });
    let Some(i) = d.junction.arm_at(a) else { return };
    let arm = &mut d.junction.arms[i];
    if !arm.lanes.is_empty() {
        if ui.button(icons::labelled(Icon::Restart, tr("Lanes as the road's"))).on_hover_text(tr("Forget the lanes laid out here: the road's own run straight through")).clicked() {
            arm.lanes.clear();
            arm.hold = None;
            arm.taper = None;
        }
        Grid::new("cj taper").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Held for"));
            auto_num(ui, &mut arm.hold, (ap.zone - ap.crosswalk.map(|c| c.1).unwrap_or(0.0).max(ap.stop.map(|s| s.1).unwrap_or(0.0)) - 0.5).max(0.0), 0.5, 0.0..=200.0, " m", tr("As given"), tr("How far the lanes keep the stop line's layout past it (a turn lane's length)"));
            ui.end_row();
            ui.label(tr("Taper"));
            auto_num(ui, &mut arm.taper, ap.taper, 0.5, 3.0..=200.0, " m", tr("As given"), tr("Over how long the roadway turns from the stop line's lanes into the road's"));
            ui.end_row();
        });
    }
    if let Some(l) = pick {
        cj.sel = edit::Selection::from([Item::Lane(a, l)]);
        return;
    }
    if joined {
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Joined to the road on the map: its type is that road's, so they line up. Another road type: build the junction, then change the road's type.")).small().color(pal().text_dim));
        return;
    }
    ui.add_space(4.0);
    section(ui, Icon::Road, tr("Road type"));
    ui.horizontal(|ui| {
        ui.label(tr("Lanes in"));
        lanes_pick(ui, "cj in", &mut cj.want_lanes.0);
        ui.label(trc("which way: out of the junction", "out"));
        lanes_pick(ui, "cj out", &mut cj.want_lanes.1);
    });
    ui.add(egui::TextEdit::singleline(&mut cj.road_search).hint_text(tr("Search road types")).desired_width(f32::INFINITY)).on_hover_text(tr("Words of the road type's name or folder"));
    let current = cj.draft.as_ref().and_then(|d| d.junction.arm_at(a).map(|i| d.junction.arms[i].road.clone())).unwrap_or_default();
    let mut chosen: Option<(String, Profile)> = None;
    egui::ScrollArea::vertical().id_salt("cj roads").max_height(200.0).show(ui, |ui| {
        let mut shown = 0;
        for asset in lib.filter(Kind::Spline, Some(Category::Roads), &cj.road_search).take(400) {
            if shown >= 60 {
                break;
            }
            let prof = cj.profiles.entry(asset.rel.to_lowercase()).or_insert_with(|| None).clone();
            let prof = prof.or_else(|| {
                let m = assets.spline(&asset.rel)?;
                let p = crate::cjunction::map::is_road(&m).then(|| Profile::read(&m, false, false));
                cj.profiles.insert(asset.rel.to_lowercase(), p.clone());
                p
            });
            let Some(prof) = prof else { continue };
            let (pi, po) = prof.lane_counts();
            if cj.want_lanes.0.map(|w| w != pi).unwrap_or(false) || cj.want_lanes.1.map(|w| w != po).unwrap_or(false) {
                continue;
            }
            shown += 1;
            let on = asset.rel.eq_ignore_ascii_case(&current);
            let text = format!("{}  ({pi}+{po} · {:.1} m)", asset.name, prof.roadway_width());
            if ui.selectable_label(on, text).on_hover_text(format!("{}\n{} {:.1} / {:.1} m", asset.rel, tr("Footways"), prof.walk_left, prof.walk_right)).clicked() {
                chosen = Some((asset.rel.clone(), prof));
            }
        }
        if shown == 0 {
            ui.label(RichText::new(tr("No road type loaded so far fits: wait a moment, search, or make one")).small().color(pal().text_dim));
        }
    });
    if ui.button(icons::labelled(Icon::Road, tr("Make a road type…"))).on_hover_text(tr("Opens the road types window, where a road of any lanes and widths is made; it then shows in this list")).clicked() {
        actions.push(Action::RoadTypes);
    }
    if let Some((rel, prof)) = chosen
        && let Some(d) = cj.draft.as_mut()
        && let Some(i) = d.junction.arm_at(a)
    {
        let arm = &mut d.junction.arms[i];
        arm.road = rel;
        // (lanes laid out for the old road go back to the new one's)
        arm.lanes.clear();
        arm.profile = prof;
    }
}

fn lane(cj: &mut ComplexJunctions, ui: &mut egui::Ui, a: u32, l: u32, plan: &Plan) {
    let title = format!("{} · {}", arm_name(cj, a), tr("lane"));
    section(ui, Icon::Road, &title);
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(i) = d.junction.arm_at(a) else { return };
    let ap = plan.arms.get(i).cloned().unwrap_or_default();
    let shown = ap.gate.iter().position(|g| g.id == l).and_then(|g| ap.arrows.get(g).copied()).unwrap_or(0);
    let left_hand = d.junction.left_hand;
    let mut after: Option<(bool, bool)> = None;
    let mut gone = false;
    {
        let lanes = d.junction.arms[i].gate_lanes();
        let Some(me) = lanes.iter().find(|g| g.id == l).cloned() else { return };
        let mut lane = me.clone();
        Grid::new("cj lane").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Goes"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut lane.way, Way::In, tr("In")).on_hover_text(tr("Traffic on it comes into the junction"));
                ui.selectable_value(&mut lane.way, Way::Out, tr("Out")).on_hover_text(tr("Traffic on it leaves the junction"));
            });
            ui.end_row();
            ui.label(tr("Across"));
            num(ui, &mut lane.x, 0.05, -40.0..=40.0, " m", tr("Its middle, right of the arm's middle line looking out (or drag it in the plan)"));
            ui.end_row();
            ui.label(tr("Width"));
            num(ui, &mut lane.width, 0.05, 1.5..=8.0, " m", tr("How wide it is (or drag its edge's handle in the plan)"));
            ui.end_row();
            ui.label(tr("For"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut lane.kind, LaneKind::General, trc("every road user", "All")).on_hover_text(tr("A lane for all traffic"));
                ui.selectable_value(&mut lane.kind, LaneKind::Bus, tr("Buses")).on_hover_text(tr("A bus lane: its surface red by the stop line"));
                ui.selectable_value(&mut lane.kind, LaneKind::Cycle, tr("Bicycles")).on_hover_text(tr("A cycle lane: its surface green; no car's way runs along it (OMSI has no cyclists)"));
            });
            ui.end_row();
        });
        if lane.way == Way::In {
            ui.label(RichText::new(tr("Arrows: the ways traffic may go from it")).small().strong());
            ui.horizontal(|ui| {
                let mut bits = lane.arrows.unwrap_or(shown);
                for (b, icon, hint) in [
                    (arrow::BACK, Icon::Reverse, tr("Back the way it came (a U-turn)")),
                    (arrow::LEFT, Icon::Left, tr("Turn left")),
                    (arrow::STRAIGHT, Icon::Up, tr("Straight on")),
                    (arrow::RIGHT, Icon::Right, tr("Turn right")),
                ] {
                    if ui.selectable_label(bits & b != 0, icon.text(18.0)).on_hover_text(hint).clicked() {
                        bits ^= b;
                        lane.arrows = Some(bits);
                    }
                }
                let mut auto = lane.arrows.is_none();
                if check(ui, &mut auto, tr("As it lies")).on_hover_text(if left_hand { tr("Given by where it lies: by the kerb it turns left, by the middle right, between straight on") } else { tr("Given by where it lies: by the kerb it turns right, by the middle left, between straight on") }).changed() {
                    lane.arrows = if auto { None } else { Some(shown) };
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(icons::labelled(Icon::Add, tr("Lane on its left"))).on_hover_text(tr("A lane like it on its left (looking out along the arm); the lanes further left move over")).clicked() {
                after = Some((true, true));
            }
            if ui.button(icons::labelled(Icon::Add, tr("Lane on its right"))).on_hover_text(tr("A lane like it on its right (looking out along the arm); the lanes further right move over")).clicked() {
                after = Some((true, false));
            }
            gone = ui.add_enabled(lanes.len() > 1, egui::Button::new(icons::labelled(Icon::Delete, tr("Remove")))).on_hover_text(tr("This lane goes; the roadway narrows to the others")).clicked();
        });
        if lane != me
            && let Some(g) = d.junction.arms[i].own_lanes().iter_mut().find(|g| g.id == l)
        {
            *g = lane;
        }
    }
    if let Some((_, left)) = after
        && let Some(id) = edit::add_lane(&mut d.junction, a, l, left)
    {
        cj.sel = edit::Selection::from([Item::Lane(a, id)]);
    }
    if gone {
        edit::delete(d, &edit::Selection::from([Item::Lane(a, l)]));
        cj.sel = edit::Selection::from([Item::Arm(a)]);
    }
    ui.add_space(4.0);
    if ui.button(icons::labelled(Icon::Arm, tr("The arm's settings"))).on_hover_text(tr("Pick the arm this lane belongs to")).clicked() {
        cj.sel = edit::Selection::from([Item::Arm(a)]);
    }
}

fn corner(cj: &mut ComplexJunctions, ui: &mut egui::Ui, a: u32, plan: &Plan) {
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(i) = d.junction.arm_at(a) else { return };
    let n = d.junction.arms.len();
    section(ui, Icon::Arc, &format!("{} {} – {}", tr("Corner between arms"), i + 1, (i + 1) % n + 1));
    let c = plan.corners.get(i).cloned().unwrap_or_default();
    let next = d.junction.arms[(i + 1) % n].clone();
    let arm = &mut d.junction.arms[i];
    let free = arm.corner_free.is_some();
    ui.horizontal(|ui| {
        if ui.selectable_label(!free, tr("Round")).on_hover_text(tr("An arc of one radius (drag its diamond in the plan)")).clicked() {
            arm.corner_free = None;
        }
        if ui.selectable_label(free, tr("Free")).on_hover_text(tr("A curve drawn freely: drag where it leaves each kerb and its two handles in the plan")).clicked() && !free && c.kerb.len() > 1 {
            arm.corner_free = Some(crate::cjunction::geom::free_of(&c, arm, &next));
        }
    });
    Grid::new("cj corner").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        match &mut arm.corner_free {
            None => {
                ui.label(tr("Radius"));
                num(ui, &mut arm.corner, 0.1, 0.0..=80.0, " m", tr("Bigger: a wider, smoother turn and longer arms; 0: a sharp corner"));
                ui.end_row();
            }
            Some(f) => {
                let Free { ta, la, tb, lb } = f;
                ui.label(tr("Leaves this arm at"));
                num(ui, ta, 0.1, -50.0..=200.0, " m", tr("How far out from the centre the kerb leaves this arm's line"));
                ui.end_row();
                ui.label(tr("Meets the next at"));
                num(ui, tb, 0.1, -50.0..=200.0, " m", tr("How far out from the centre the kerb meets the next arm's line"));
                ui.end_row();
                ui.label(tr("Pull"));
                ui.horizontal(|ui| {
                    num(ui, la, 0.1, 0.0..=200.0, " m", tr("How far the curve runs on along this arm's kerb before it bends"));
                    num(ui, lb, 0.1, 0.0..=200.0, " m", tr("How far it comes in along the next arm's kerb"));
                });
                ui.end_row();
            }
        }
        ui.label(tr("Slip lane"));
        ui.horizontal(|ui| {
            let mut on = arm.slip.is_some();
            if check(ui, &mut on, tr("With an island")).on_hover_text(tr("Turning traffic takes a lane of its own round the corner, cut off from the junction by an island, with a zebra crossing over it")).changed() {
                arm.slip = on.then_some(5.0);
                if on && arm.corner_free.is_none() {
                    arm.corner = arm.corner.max(20.0);
                }
            }
            if let Some(w) = &mut arm.slip {
                num(ui, w, 0.05, 3.0..=10.0, " m", tr("How wide the slip lane is"));
            }
        });
        ui.end_row();
        ui.label(tr("Kerb"));
        auto_num(ui, &mut arm.corner_kerb, c.kerb_h.0, 0.005, 0.0..=0.5, " m", tr("The roads'"), tr("How high the kerb round this corner stands over the road; 0: level"));
        ui.end_row();
        ui.label(tr("Footway"));
        auto_num(ui, &mut arm.corner_walk, c.walk.0.max(c.walk.1), 0.05, 0.0..=15.0, " m", tr("The roads'"), tr("How wide the footway round this corner is; 0: none"));
        ui.end_row();
    });
}

fn markings(cj: &mut ComplexJunctions, ui: &mut egui::Ui, a: u32, plan: &Plan) {
    let title = format!("{} · {}", arm_name(cj, a), tr("crossing and stop line"));
    section(ui, Icon::Walk, &title);
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(i) = d.junction.arm_at(a) else { return };
    let ap = plan.arms.get(i).cloned().unwrap_or_default();
    let width = d.junction.crosswalk_width;
    let arm = &mut d.junction.arms[i];
    Grid::new("cj marks").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        check(ui, &mut arm.crosswalk, tr("Zebra crossing")).on_hover_text(tr("A zebra crossing over this arm"));
        ui.label("");
        ui.end_row();
        if arm.crosswalk {
            ui.label(tr("At"));
            auto_num(ui, &mut arm.crosswalk_at, ap.crosswalk.map(|c| c.0).unwrap_or(0.0), 0.1, 0.0..=200.0, " m", tr("By the corners"), tr("Its near edge this far out from the centre (or drag it in the plan)"));
            ui.end_row();
            ui.label(tr("Width"));
            auto_num(ui, &mut arm.crosswalk_w, width, 0.05, 2.0..=10.0, " m", tr("The junction's"), tr("How wide it is along the road"));
            ui.end_row();
        }
        check(ui, &mut arm.stop_line, tr("Stop line")).on_hover_text(tr("A stop line across the lanes coming in"));
        ui.label("");
        ui.end_row();
        if arm.stop_line {
            ui.label(tr("At"));
            auto_num(ui, &mut arm.stop_at, ap.stop.map(|s| s.0).unwrap_or(0.0), 0.1, 0.0..=200.0, " m", tr("After the crossing"), tr("This far out from the centre (or drag it in the plan); the ways through begin at it"));
            ui.end_row();
        }
    });
}

fn island(cj: &mut ComplexJunctions, ui: &mut egui::Ui, id: u32) {
    section(ui, Icon::Polygon, tr("Island"));
    let pt = cj.sel.iter().find_map(|i| if let Item::IslandPt(x, k) = i { (*x == id).then_some(*k) } else { None });
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(isl) = d.junction.islands.iter_mut().find(|x| x.id == id) else { return };
    Grid::new("cj island").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Kind"));
        ui.horizontal(|ui| {
            if ui.selectable_label(isl.raised, tr("Raised")).on_hover_text(tr("Raised with a kerb round it, paved like the footways; walkers may cross over it")).clicked() {
                isl.raised = true;
                isl.area = false;
            }
            if ui.selectable_label(!isl.raised && !isl.area, trc("road markings", "Painted")).on_hover_text(tr("Only painted on the road: an outline and hatching")).clicked() {
                isl.raised = false;
                isl.area = false;
            }
            if ui.selectable_label(!isl.raised && isl.area, tr("Surface")).on_hover_text(tr("A patch of another surface laid on the road: cobbles, a coloured box, a tram's track bed")).clicked() {
                isl.raised = false;
                isl.area = true;
            }
        });
        ui.end_row();
        if isl.raised || isl.area {
            picture(ui, "cj island picture", trc("texture of a surface", "Picture"), &mut isl.surface, tr("Its top's picture: any texture file (copied beside the junction when it is saved); none: the footways'"));
            ui.end_row();
        }
        ui.label(tr("Rounded"));
        num(ui, &mut isl.round, 0.05, 0.0..=10.0, " m", tr("Its corners rounded this much"));
        ui.end_row();
        if let Some(k) = pt
            && let Some(p) = isl.pts.get_mut(k)
        {
            ui.label(format!("{} {}", tr("Corner"), k + 1));
            ui.horizontal(|ui| {
                num(ui, &mut p.x, 0.05, -500.0..=500.0, " m", tr("East of the centre"));
                num(ui, &mut p.y, 0.05, -500.0..=500.0, " m", tr("North of the centre"));
            });
            ui.end_row();
        }
    });
    ui.label(RichText::new(format!("{} {} · {}", isl.pts.len(), tr("corners"), tr("drag them in the plan; Del removes the picked ones"))).small().color(pal().text_dim));
}

fn crossing(cj: &mut ComplexJunctions, ui: &mut egui::Ui, id: u32) {
    section(ui, Icon::Walk, tr("Zebra crossing"));
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(c) = d.junction.crossings.iter_mut().find(|x| x.id == id) else { return };
    Grid::new("cj crossing").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
        ui.label(tr("Width"));
        num(ui, &mut c.width, 0.05, 1.0..=10.0, " m", tr("How wide it is along the road"));
        ui.end_row();
    });
    ui.label(RichText::new(tr("Its ends join the footway or island they lie on (within 3 m): drag them in the plan.")).small().color(pal().text_dim));
}

fn link(cj: &mut ComplexJunctions, ui: &mut egui::Ui, k: crate::cjunction::LinkKey, plan: &Plan) {
    section(ui, Icon::Route, tr("Way through"));
    let Some(d) = cj.draft.as_mut() else { return };
    let Some(l) = plan.links.iter().find(|l| l.key == k) else {
        ui.label(RichText::new(tr("This way is taken away. Draw it again with the Connect tool, or delete nothing.")).color(pal().text_dim));
        return;
    };
    let name = |(arm, lane): (usize, usize)| format!("{} {} · {} {}", tr("arm"), arm + 1, tr("lane"), lane + 1);
    ui.label(format!("{}: {}", trc("the arm a lane comes from", "From"), name(l.from)));
    ui.label(format!("{}: {}", trc("the arm a lane goes to", "To"), name(l.to)));
    ui.label(RichText::new(if l.auto { tr("Given by the lane's arrows") } else { tr("Added by hand") }).small().color(pal().text_dim));
    if l.slip.is_some() {
        ui.label(RichText::new(tr("Runs round the slip lane, along its kerb")).small().color(pal().text_dim));
    } else {
        let bent = d.junction.bends.iter().position(|(x, _)| *x == k);
        match bent {
            Some(b) => {
                Grid::new("cj link").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Pull"));
                    ui.horizontal(|ui| {
                        let v = &mut d.junction.bends[b].1;
                        num(ui, &mut v[0], 0.1, 0.0..=200.0, " m", tr("How far it runs on straight from the stop line before it turns"));
                        num(ui, &mut v[1], 0.1, 0.0..=200.0, " m", tr("How far it comes in straight to the lane out"));
                    });
                    ui.end_row();
                });
                if ui.button(icons::labelled(Icon::Restart, tr("As drawn by itself"))).on_hover_text(tr("Forget the bend: the smooth turn again")).clicked() {
                    d.junction.bends.remove(b);
                }
            }
            None => {
                ui.label(RichText::new(tr("Drag its two handles in the plan to bend it (round an island, say)")).small().color(pal().text_dim));
            }
        }
    }
    if ui.button(icons::labelled(Icon::LinkOff, trc("a lane", "Take it away"))).on_hover_text(tr("No traffic goes this way (Del)")).clicked() {
        edit::delete(d, &edit::Selection::from([Item::Link(k)]));
        cj.sel.clear();
    }
}
