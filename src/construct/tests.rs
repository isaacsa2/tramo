use glam::Vec2;
use tramo_mesh::Mesh;

use super::*;
use crate::editable::Light;

fn cells(rows: &[&str]) -> BTreeMap<Cell, Finish> {
    rows.iter().enumerate().flat_map(|(y, r)| r.chars().enumerate().filter(|(_, c)| *c == '#').map(move |(x, _)| ((x as i32, y as i32), Finish::Paving))).collect()
}

/// Walls along every outer side of the floor.
fn walled(mut p: Plan) -> Plan {
    for &(x, y) in p.floor.keys() {
        for e in [Edge { x, y, north: false }, Edge { x, y: y + 1, north: false }, Edge { x, y, north: true }, Edge { x: x + 1, y, north: true }] {
            if !e.cells().iter().all(|c| p.floor.contains_key(c)) {
                p.walls.insert(e, Wall { look: Finish::Plaster, opening: None });
            }
        }
    }
    p
}

fn part(p: &Plan, name: &str) -> Mesh {
    p.model().parts.into_iter().find(|x| x.name == name).map(|x| x.mesh).unwrap_or_default()
}

fn volume(m: &Mesh) -> f32 {
    let t = m.triangles(0.0);
    t.indices.chunks(3).map(|c| t.positions[c[0] as usize].dot(t.positions[c[1] as usize].cross(t.positions[c[2] as usize]))).sum::<f32>() / 6.0
}

fn closed(m: &Mesh, what: &str) {
    assert!(m.is_valid() && !m.is_empty(), "{what}");
    let open: Vec<_> = m.edge_faces().into_iter().filter(|(_, f)| f.len() != 2).collect();
    assert!(open.is_empty(), "{what}: {} edges not shared by two faces, e.g. {:?}", open.len(), open.iter().take(3).map(|(e, _)| (m.positions[e.0 as usize], m.positions[e.1 as usize])).collect::<Vec<_>>());
}

/// The highest a mesh is over a place on the ground.
fn top_at(m: &Mesh, p: Vec2) -> Option<f32> {
    let t = m.triangles(0.0);
    t.indices
        .chunks(3)
        .filter_map(|c| {
            let [a, b, c] = [c[0], c[1], c[2]].map(|i| t.positions[i as usize]);
            let area = (b - a).truncate().perp_dot((c - a).truncate());
            if area.abs() < 1e-9 {
                return None;
            }
            let (u, v) = ((b.truncate() - p).perp_dot(c.truncate() - p) / area, (c.truncate() - p).perp_dot(a.truncate() - p) / area);
            let w = 1.0 - u - v;
            (u.min(v).min(w) > -1e-3).then_some(a.z * u + b.z * v + c.z * w)
        })
        .reduce(f32::max)
}

fn floors() -> Vec<(&'static str, BTreeMap<Cell, Finish>)> {
    vec![
        ("rectangle", cells(&["######", "######", "######"])),
        ("one cell", cells(&["#"])),
        ("L", cells(&["######", "######", "##", "##"])),
        ("U", cells(&["######", "##..##", "##..##"])),
        ("yard", cells(&["######", "#....#", "#....#", "######"])),
        ("bay too narrow for the overhang", cells(&["###", "#.#", "#.#"])),
        ("two", cells(&["##...##", "##...##"])),
        ("touching at a corner", cells(&["##", "##", "..##", "..##"])),
    ]
}

#[test]
fn a_room_with_doors_and_windows_is_closed_and_holds_what_is_left_of_its_walls() {
    let mut p = Plan { roof: RoofKind::None, ..Plan::default() };
    for e in Edge::between((0, 0), (4, 3), true) {
        p.walls.insert(e, Wall { look: Finish::Plaster, opening: None });
    }
    assert_eq!(p.walls.len(), 14);
    let door = Edge { x: 1, y: 0, north: false };
    p.walls.get_mut(&door).unwrap().opening = Some(Opening::Door);
    // (a window at each side of a corner, and two in a row)
    for e in [Edge { x: 3, y: 0, north: false }, Edge { x: 4, y: 0, north: true }, Edge { x: 4, y: 1, north: true }] {
        p.walls.get_mut(&e).unwrap().opening = Some(Opening::Window);
    }
    let m = part(&p, "Walls");
    closed(&m, "room");
    let ring = (4.0 + WALL) * (3.0 + WALL) - (4.0 - WALL) * (3.0 - WALL);
    let holes = (1.0 - 2.0 * JAMB) * WALL * ((HEAD + 0.01) + 3.0 * (HEAD - SILL));
    let want = ring * (p.floor_height + p.wall_height + SINK) - holes;
    assert!((volume(&m) - want).abs() < 0.01, "{} m³, not {want}", volume(&m));
    // nothing of the south wall is in the door's place, and there is wall beside and over it
    let t = m.triangles(0.0);
    let south = |x: f32, z: f32| {
        t.indices.chunks(3).any(|c| {
            let c = [c[0], c[1], c[2]].map(|i| t.positions[i as usize]);
            let [a, b, d] = c.map(|p| Vec2::new(p.x, p.z) - Vec2::new(x, z));
            let area = (b - a).perp_dot(d - a);
            let (u, v) = (b.perp_dot(d) / area, d.perp_dot(a) / area);
            area.abs() > 1e-9 && c.iter().all(|p| p.y < 0.5) && u >= 0.0 && v >= 0.0 && u + v <= 1.0
        })
    };
    assert!(!south(1.5, 1.2), "the door's place is walled up");
    assert!(south(0.52, 1.2) && south(1.52, 2.4), "there is no wall round the door");
}

#[test]
fn walls_that_meet_cross_and_change_their_material_are_closed() {
    let mut p = Plan { roof: RoofKind::None, ..Plan::default() };
    for (a, b, look) in [((0, 2), (6, 2), Finish::Brick), ((3, 0), (3, 5), Finish::Plaster), ((6, 2), (9, 2), Finish::Wood), ((0, 0), (0, 2), Finish::Brick), ((0, 0), (3, 0), Finish::Concrete)] {
        for e in Edge::between(a, b, false) {
            p.walls.insert(e, Wall { look, opening: ((e.x + e.y) % 2 == 0).then_some(Opening::Window) });
        }
    }
    closed(&part(&p, "Walls"), "walls");
    let m = p.model();
    for f in ["TC_brick.dds", "TC_plaster.dds", "TC_wood.dds", "TC_concrete.dds", "TC_glass.dds"] {
        assert!(m.materials.iter().any(|x| x.texture.as_deref() == Some(f)), "{f}");
    }
    assert_eq!(m.parts.last().unwrap().name, "Glass");
    // the picture is in metres: as far apart on it as on the wall
    for part in &m.parts {
        for f in &part.mesh.faces {
            let size = if m.materials[f.material as usize].texture.as_deref() == Some("TC_brick.dds") { 1.6 } else { 2.0 };
            let (a, b) = (part.mesh.positions[f.verts[0] as usize], part.mesh.positions[f.verts[1] as usize]);
            assert!((f.uvs[0].distance(f.uvs[1]) * size - a.distance(b)).abs() < 1e-3, "{}", part.name);
        }
    }
}

#[test]
fn the_roof_covers_the_whole_floor_and_the_walls_end_under_it() {
    for (what, floor) in floors() {
        for (roof, turned, overhang) in [(RoofKind::Flat, false, 0.3), (RoofKind::Gabled, false, 0.3), (RoofKind::Gabled, true, 0.3), (RoofKind::Gabled, false, 0.9), (RoofKind::Flat, false, 1.5)] {
            let what = format!("{what}, {roof:?}, turned {turned}, {overhang} m over");
            let p = walled(Plan { floor: floor.clone(), columns: [(0, 0), (1, 1)].into(), roof, turned, overhang, ..Plan::default() });
            let roof_mesh = part(&p, "Roof");
            closed(&roof_mesh, &what);
            let walls = part(&p, "Walls");
            closed(&walls, &what);
            closed(&part(&p, "Columns"), &what);
            let top = p.floor_height + p.wall_height;
            for &(x, y) in p.floor.keys() {
                for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.5), (-0.1, 0.5), (1.1, 0.5)] {
                    let q = Vec2::new(x as f32 + dx, y as f32 + dy);
                    let z = top_at(&roof_mesh, q).unwrap_or_else(|| panic!("{what}: no roof over {q}"));
                    assert!(z > top, "{what}: the roof is {z} high over {q}, the walls {top}");
                }
            }
            // no wall stands out of the roof, and each reaches up into it
            for m in [&walls, &part(&p, "Columns")] {
                for v in &m.positions {
                    let z = top_at(&roof_mesh, v.truncate()).unwrap_or_else(|| panic!("{what}: a wall beside the roof at {v}"));
                    assert!(v.z < z, "{what}: {v} stands out of the roof at {z}");
                }
            }
            // (beside another piece a wall may end under that one's lower eaves)
            for e in p.walls.keys().filter(|_| p.pieces().len() == 1 || overhang < 0.5) {
                let [a, b] = e.ends().map(|(x, y)| Vec2::new(x as f32, y as f32));
                let q = (a + b) * 0.5;
                let (w, r) = (top_at(&walls, q).unwrap(), top_at(&roof_mesh, q).unwrap());
                assert!(w > r - ROOF - 0.03, "{what}: the wall at {q} ends at {w}, under a gap to the roof at {r}");
            }
        }
    }
}

#[test]
fn no_floor_no_roof_and_no_opening_a_plain_wall() {
    let mut p = Plan::default();
    assert!(p.is_empty() && p.model().parts.is_empty());
    p.walls.insert(Edge { x: 0, y: 0, north: true }, Wall { look: Finish::Brick, opening: None });
    let names: Vec<String> = p.model().parts.into_iter().map(|p| p.name).collect();
    assert_eq!(names, ["Walls"]);
    assert_eq!(part(&p, "Walls").faces.len(), 6);
}

#[test]
fn painting_takes_what_is_joined_and_alike() {
    let mut p = walled(Plan { floor: cells(&["##..##"]), ..Plan::default() });
    assert_eq!(p.floor_like((0, 0)).len(), 2);
    p.floor.insert((1, 0), Finish::Tiles);
    assert_eq!(p.floor_like((0, 0)), [(0, 0)]);
    let e = Edge { x: 0, y: 0, north: false };
    assert_eq!(p.walls_like(e).len(), 6);
    p.walls.get_mut(&Edge { x: 1, y: 0, north: false }).unwrap().look = Finish::Brick;
    assert_eq!(p.walls_like(e).len(), 5);
}

#[test]
fn a_shelter_is_saved_as_an_object_and_read_back_to_be_built_on() {
    let dir = std::env::temp_dir().join(format!("om-construct-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let roots = Roots { omsi: dir.join("omsi"), content: dir.join("content") };
    let plan = Plan::shelter();
    assert!(save(&roots, None, "x", &Plan::default(), true).is_err(), "nothing is no object");
    let rel = save(&roots, None, "Abrigo São João", &plan, true).unwrap();
    assert!(crate::own::is_made(&rel), "{rel}");
    assert!(!roots.omsi.exists(), "the installation is left alone");
    // what was built comes back as it was, and makes the same object; worked on by hand it is told
    let src = editable::load(&roots, &rel).unwrap();
    assert_eq!(src.build.as_ref(), Some(&plan));
    assert!(plan.made(&src.model));
    let mut by_hand = src.model.clone();
    by_hand.parts[1].mesh.positions.iter_mut().for_each(|p| p.x += 0.3);
    assert!(!plan.made(&by_hand));
    // the game's own readers take it: a mesh a part, collision, every picture there
    let path = omsi_cfg::resolve_path(&roots.content, &rel);
    let sco = omsi_scenery::sco::SceneryObject::load(&path).unwrap();
    assert_eq!(sco.model.meshes.len(), src.model.parts.len());
    let text = omsi_cfg::decode_text(&std::fs::read(&path).unwrap());
    assert!(text.contains("[collision_mesh]") && text.contains("[matl_alpha]\r\n2"), "{text}");
    let here = path.parent().unwrap();
    for m in &sco.model.meshes {
        assert!(!omsi_o3d::load_mesh(&here.join("model").join(&m.file)).unwrap().triangles.is_empty());
    }
    for m in &src.model.materials {
        let t = here.join("texture").join(m.texture.as_deref().unwrap());
        assert!(crate::models::picture(None, Some(&t)).is_some(), "{}", t.display());
    }
    // built on and saved again: the same file, the lamp put on it meanwhile kept
    let mut lit = src.clone();
    lit.lights.push(Light::default());
    editable::save(&roots, &rel, &lit).unwrap();
    let mut more = plan.clone();
    more.roof = RoofKind::Gabled;
    assert_eq!(save(&roots, Some(&rel), "Abrigo", &more, false).unwrap(), rel);
    let back = editable::load(&roots, &rel).unwrap();
    assert_eq!((back.build.as_ref(), back.lights.len(), back.collision), (Some(&more), 1, false));
    // a new one beside it
    assert_ne!(save(&roots, None, "Abrigo São João", &more, true).unwrap(), rel);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_object_stands_round_its_origin_and_a_plan_from_a_file_is_held() {
    let mut p = Plan::default();
    p.floor = cells(&["####", "####"]).into_iter().map(|((x, y), f)| ((x + 20, y - 7), f)).collect();
    p.columns.insert((20, -7));
    let c = p.centred();
    assert_eq!(c.floor.keys().next(), Some(&(-2, -1)));
    assert_eq!(c.columns.first(), Some(&(-2, -1)));
    assert_eq!(c.centred(), c);
    p.floor.insert((i32::MAX, 0), Finish::Wood);
    p.wall_height = f32::NAN;
    p.pitch = 1e9;
    let h = p.held();
    assert_eq!((h.floor.len(), h.wall_height, h.pitch), (8, Plan::default().wall_height, 50.0));
}
