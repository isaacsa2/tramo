//! What slows a generated street down: speed humps with the wheels' own surface, and the signs
//! for them and for the speed limits OpenStreetMap has.

use std::f32::consts::TAU;

use glam::{DVec2, Mat4, Vec2, Vec3};
use tramo_mesh::primitives::Primitive;
use tramo_mesh::{Face, Material, Mesh, Model, Part};
use tramo_roadnet as rn;
use rn::design::{Hump, HumpKind};
use rn::Region;

use crate::editable::Source;
use crate::install::Roots;

/// How far the hump's edges go into the road, so that no gap shows on an uneven one (m).
const SINK: f32 = 0.025;
/// The gutter left open at the kerb (m).
const GUTTER: f64 = 0.15;
/// The speed the traffic takes a hump at (km/h).
pub fn speed_over(kind: HumpKind) -> f64 {
    match kind {
        HumpKind::Bump => 20.0,
        _ => 30.0,
    }
}

/// How high it is (m): the humps of Brazil's rules (CONTRAN 600/2016: 1.5 m long and 6 to 8 cm
/// high, 3.7 m long and 8 to 10 cm high), which others are close to.
pub fn height(kind: HumpKind) -> f32 {
    match kind {
        HumpKind::Bump => 0.07,
        HumpKind::Hump => 0.09,
        HumpKind::Table => 0.1,
    }
}

/// How high it is `y` metres before or past its middle.
fn profile(kind: HumpKind, length: f32, y: f32) -> f32 {
    let (h, half) = (height(kind), length * 0.5);
    match kind {
        HumpKind::Table => h * ((half - y.abs()) / 1.2).clamp(0.0, 1.0),
        _ => h * (1.0 - (y / half).powi(2)).max(0.0),
    }
}

/// How a country paints its humps and signs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Manner {
    /// Slanting yellow bars; yellow diamonds.
    Latin,
    /// White teeth on the ramps; yellow diamonds, limits on a white board in mph.
    American,
    /// White teeth on the ramps; red triangles and rings (`mph`: the limits in miles).
    European { mph: bool },
}

fn manner(region: Region) -> Manner {
    match region {
        Region::LatinAmerica => Manner::Latin,
        Region::NorthAmerica => Manner::American,
        Region::British => Manner::European { mph: true },
        _ => Manner::European { mph: false },
    }
}

type Paint = tiny_skia::Paint<'static>;

fn paint(c: [u8; 3]) -> Paint {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], 255);
    p.anti_alias = true;
    p
}

fn polygon(px: &mut tiny_skia::Pixmap, pts: &[(f32, f32)], c: [u8; 3]) {
    let mut b = tiny_skia::PathBuilder::new();
    for (i, p) in pts.iter().enumerate() {
        if i == 0 { b.move_to(p.0, p.1) } else { b.line_to(p.0, p.1) }
    }
    b.close();
    if let Some(path) = b.finish() {
        px.fill_path(&path, &paint(c), tiny_skia::FillRule::Winding, tiny_skia::Transform::identity(), None);
    }
}

/// The hump's picture from above, `width` x `length` metres.
fn hump_picture(kind: HumpKind, width: f32, length: f32, how: Manner, crossing: bool) -> Option<image::RgbaImage> {
    const PER_M: f32 = 64.0;
    let (w, h) = ((width * PER_M).round().min(1024.0), (length * PER_M).round().max(64.0));
    let (kx, ky) = (w / width, h / length);
    let mut px = tiny_skia::Pixmap::new(w as u32, h as u32)?;
    px.fill(tiny_skia::Color::from_rgba8(66, 66, 68, 255));
    let mut poly = |pts: &[(f32, f32)], c: [u8; 3]| polygon(&mut px, &pts.iter().map(|p| (p.0 * kx, p.1 * ky)).collect::<Vec<_>>(), c);
    const YELLOW: [u8; 3] = [226, 172, 30];
    const WHITE: [u8; 3] = [222, 222, 218];
    let ramp = if kind == HumpKind::Table { 1.2 } else { length * 0.5 };
    match how {
        Manner::Latin => {
            // (bars at 45 degrees; on a raised piece of road they are on its ramps only)
            let bands: &[(f32, f32)] = if kind == HumpKind::Table { &[(0.0, 1.2), (length - 1.2, length)] } else { &[(0.0, length)] };
            for &(a, b) in bands {
                let mut x = -(b - a);
                while x < width {
                    poly(&[(x, b), (x + 0.45, b), (x + 0.45 + b - a, a), (x + b - a, a)], YELLOW);
                    x += 0.9;
                }
            }
        }
        _ => {
            let n = (width / 1.1).round().max(2.0);
            let step = width / n;
            for i in 0..n as usize {
                let x = (i as f32 + 0.5) * step;
                let (r, deep) = (step * 0.32, ramp * 0.8);
                poly(&[(x - r, length), (x + r, length), (x, length - deep)], WHITE);
                poly(&[(x - r, 0.0), (x + r, 0.0), (x, deep)], WHITE);
            }
        }
    }
    if crossing {
        let n = (width / 1.0).floor().max(1.0);
        for i in 0..n as usize {
            let x = (width - (n - 0.5)) * 0.5 + i as f32;
            poly(&[(x, 1.5), (x + 0.5, 1.5), (x + 0.5, length - 1.5), (x, length - 1.5)], WHITE);
        }
    }
    let mut img = image::RgbaImage::from_raw(w as u32, h as u32, px.take())?;
    // (the grain of asphalt, over the paint too)
    for (x, y, p) in img.enumerate_pixels_mut() {
        let g = (rn::geom::hash01(x as i64, y as i64, 7) * 22.0 - 11.0) as i16;
        for c in &mut p.0[..3] {
            *c = (*c as i16 + g).clamp(0, 255) as u8;
        }
    }
    Some(img)
}

/// The hump's surface: +y along the road, its middle at the origin, its ends and sides let
/// into the road.
fn hump_mesh(kind: HumpKind, width: f32, length: f32) -> Mesh {
    let side = 0.12f32.min(width * 0.1);
    let xs = [(-width * 0.5, 0.0), (-width * 0.5 + side, 1.0), (width * 0.5 - side, 1.0), (width * 0.5, 0.0)];
    let ys: Vec<f32> = match kind {
        HumpKind::Table => vec![-length * 0.5, -length * 0.5 + 1.2, length * 0.5 - 1.2, length * 0.5],
        _ => (0..=12).map(|i| length * (i as f32 / 12.0 - 0.5)).collect(),
    };
    let mut m = Mesh::default();
    for y in &ys {
        for (x, full) in xs {
            m.positions.push(Vec3::new(x, *y, (profile(kind, length, *y) + SINK) * full - SINK));
        }
    }
    let uv = |p: Vec3| Vec2::new(p.x / width + 0.5, 0.5 - p.y / length);
    let n = xs.len() as u32;
    for r in 0..ys.len() as u32 - 1 {
        for c in 0..n - 1 {
            let q = vec![r * n + c, r * n + c + 1, (r + 1) * n + c + 1, (r + 1) * n + c];
            let uvs = q.iter().map(|i| uv(m.positions[*i as usize])).collect();
            let mut f = Face::new(q, uvs, 0);
            f.smooth = kind != HumpKind::Table;
            m.faces.push(f);
        }
    }
    m
}

/// Written once: the picture first, so that an object is never left without it.
fn once(roots: &Roots, rel: String, file: &str, picture: impl FnOnce() -> Option<image::RgbaImage>, source: impl FnOnce() -> Source) -> anyhow::Result<String> {
    if !roots.resolve(&rel).is_file() {
        let picture = picture().ok_or_else(|| anyhow::anyhow!("no picture"))?;
        let dir = crate::editable::folder_of(roots, &rel).0.join("texture");
        std::fs::create_dir_all(&dir)?;
        picture.save(dir.join(file))?;
        crate::editable::save(roots, &rel, &source())?;
    }
    Ok(rel)
}

/// The object of a hump `width` metres wide (made once for every tenth of a metre).
pub fn hump_object(roots: &Roots, h: &Hump, width: f64, region: Region) -> anyhow::Result<String> {
    let how = manner(region);
    let dm = (width * 10.0).round().max(10.0) as u32;
    let (width, length) = (dm as f32 / 10.0, h.kind.length() as f32);
    let paint = match how {
        Manner::Latin => "Y",
        _ => "W",
    };
    let name = format!("{:?}{}_{dm}{paint}", h.kind, if h.crossing { "X" } else { "" });
    let rel = format!("Sceneryobjects\\Tramo\\Props\\Humps\\{name}\\{name}.sco");
    let file = format!("hump_{name}.png");
    let (kind, crossing) = (h.kind, h.crossing);
    let tex = file.clone();
    once(roots, rel, &file, || hump_picture(kind, width, length, how, crossing), || {
        let top = Material { name: "Hump".into(), color: [1.0; 4], texture: Some(tex), ..Default::default() };
        // (`[surface]`: part of the road for the wheels)
        Source { name: "Speed hump".into(), model: Model { parts: vec![Part::new("Hump", hump_mesh(kind, width, length))], materials: vec![top] }, extra: "[surface]\n".into(), ..Default::default() }
    })
}

/// The stretches a hump covers across its street: (metres right of the axis, width), one for
/// each roadway where a raised median parts them.
pub fn across(s: &rn::section::Section) -> Vec<(f64, f64)> {
    use rn::section::Median;
    let (l, r) = (s.kerb_offset(0), s.kerb_offset(1));
    let mid = s.median_width * 0.5;
    if s.median_width > 0.3 && matches!(s.median, Median::Kerbed | Median::Grass) && s.lanes_fwd > 0 && s.lanes_back > 0 {
        [(-l + GUTTER, -mid - GUTTER), (mid + GUTTER, r - GUTTER)].iter().map(|(a, b)| ((a + b) * 0.5, b - a)).collect()
    } else {
        vec![((r - l) * 0.5, l + r - 2.0 * GUTTER)]
    }
    .into_iter()
    .filter(|(_, w)| *w >= 1.5)
    .collect()
}

/// What a sign says.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Sign {
    /// A limit, in km/h.
    Limit(u32),
    Hump,
}

/// A sign to be put up.
#[derive(Clone, Debug)]
pub struct SignAt {
    pub at: DVec2,
    /// The way those it is for drive.
    pub heading: f64,
    pub street: usize,
    pub sign: Sign,
}

/// How far apart the signs of one limit along one road are at least (m).
const REPEAT: f64 = 300.0;

/// The signs of a design: at each hump for each way over it, and the limits where a road's
/// begins or changes.
pub fn signs(d: &rn::Design, left_hand: bool) -> Vec<SignAt> {
    let mut out: Vec<SignAt> = Vec::new();
    // (nothing is put into a lamp, a tree or a bench)
    let free = |p: DVec2, out: &[SignAt]| d.props.iter().all(|q| q.at.distance_squared(p) > 0.7 * 0.7) && out.iter().all(|q| q.at.distance_squared(p) > 1.0);
    let mut stand = |si: usize, along: f64, with: bool, sign: Sign| {
        let st = &d.streets[si];
        let len = rn::geom::chain_length(&st.segs);
        // (right of who drives there; left where they keep left)
        let side = usize::from(with != left_hand);
        for k in 0..6 {
            // (further on from the junction, further back from the hump)
            let step = k as f64 * 1.2 * if (sign == Sign::Hump) == with { -1.0 } else { 1.0 };
            let s = along + step;
            if s < 2.0 || s > len - 2.0 {
                break;
            }
            let f = rn::geom::chain_at(&st.segs, s);
            let (sin, cos) = f.heading.to_radians().sin_cos();
            let out_of = DVec2::new(cos, -sin) * if side == 1 { 1.0 } else { -1.0 };
            let at = f.at + out_of * (st.section.kerb_offset(side) + 0.45);
            if free(at, &out) {
                let heading = rn::geom::norm_deg(f.heading + if with { 0.0 } else { 180.0 });
                out.push(SignAt { at, heading, street: st.street, sign });
                return;
            }
        }
    };
    let ways = |st: &rn::design::DStreet| [(true, st.section.lanes_fwd), (false, st.section.lanes_back)].into_iter().filter(|w| w.1 > 0).map(|w| w.0).collect::<Vec<_>>();
    for h in &d.humps {
        let Some(si) = d.streets.iter().position(|s| s.street == h.street) else { continue };
        for with in ways(&d.streets[si]) {
            let off = h.kind.length() * 0.5 + 0.4;
            stand(si, h.along + if with { -off } else { off }, with, Sign::Hump);
        }
    }
    let mut limits: Vec<(String, u32, f64, DVec2)> = Vec::new();
    for (si, st) in d.streets.iter().enumerate() {
        let s = &d.net.streets[st.street];
        let len = rn::geom::chain_length(&st.segs);
        let Some(v) = s.maxspeed.map(|v| v.round() as u32).filter(|v| (15..=130).contains(v)) else { continue };
        if len < 50.0 || s.tunnel || s.bridge || s.link {
            continue;
        }
        for with in ways(st) {
            let along = if with { 14.0 } else { len - 14.0 };
            let f = rn::geom::chain_at(&st.segs, along);
            let heading = f.heading + if with { 0.0 } else { 180.0 };
            let turn = |a: f64| (rn::geom::norm_deg(a - heading + 180.0) - 180.0).abs();
            if limits.iter().any(|(n, w, h, p)| *n == s.name && *w == v && turn(*h) < 60.0 && p.distance(f.at) < REPEAT) {
                continue;
            }
            limits.push((s.name.clone(), v, heading, f.at));
            stand(si, along, with, Sign::Limit(v));
        }
    }
    out
}

/// A board's outline: corners from its middle (m), going round to the left.
fn outline(sign: Sign, how: Manner) -> Vec<Vec2> {
    let ring = |n: usize, r: f32, from: f32| (0..n).map(|i| Vec2::from_angle(from + TAU * i as f32 / n as f32) * r).collect::<Vec<_>>();
    match (sign, how) {
        (Sign::Limit(_), Manner::American) => vec![Vec2::new(-0.3, -0.38), Vec2::new(0.3, -0.38), Vec2::new(0.3, 0.38), Vec2::new(-0.3, 0.38)],
        (Sign::Limit(_), _) => ring(28, 0.3, 0.0),
        (Sign::Hump, Manner::European { .. }) => ring(3, 0.46, TAU / 4.0),
        (Sign::Hump, _) => ring(4, 0.45, 0.0),
    }
}

/// The boards' pictures are this many metres across, and this many pixels.
const BOARD: f32 = 1.0;
const BOARD_PX: u32 = 256;

fn sign_picture(sign: Sign, how: Manner) -> Option<image::RgbaImage> {
    use tiny_skia::{FillRule, PathBuilder, Pixmap, Stroke, Transform};
    let k = BOARD_PX as f32 / BOARD;
    let mut px = Pixmap::new(BOARD_PX, BOARD_PX)?;
    let at = |p: Vec2| ((p.x + BOARD * 0.5) * k, (BOARD * 0.5 - p.y) * k);
    let shape = |by: f32| outline(sign, how).iter().map(|p| at(*p * by)).collect::<Vec<_>>();
    const RED: [u8; 3] = [186, 20, 28];
    const WHITE: [u8; 3] = [244, 244, 242];
    const BLACK: [u8; 3] = [18, 18, 20];
    const YELLOW: [u8; 3] = [250, 188, 20];
    let words = |px: &mut Pixmap, text: &str, size: f32, y: f32| -> Option<()> {
        let font = crate::osm_map::font()?;
        let (path, wide) = crate::osm_map::text_path(font, text, size * k)?;
        let to = Transform::from_translate(BOARD_PX as f32 * 0.5 - wide * 0.5, (BOARD * 0.5 - y) * k + size * k * 0.36);
        px.fill_path(&path, &paint(BLACK), FillRule::Winding, to, None);
        px.stroke_path(&path, &paint(BLACK), &Stroke { width: size * k * 0.06, ..Default::default() }, to, None);
        Some(())
    };
    let mph = |v: u32| ((v as f64 / 1.609 / 5.0).round() * 5.0) as u32;
    match (sign, how) {
        (Sign::Limit(v), Manner::American) => {
            px.fill(tiny_skia::Color::from_rgba8(BLACK[0], BLACK[1], BLACK[2], 255));
            polygon(&mut px, &shape(0.94), WHITE);
            words(&mut px, "SPEED", 0.13, 0.26)?;
            words(&mut px, "LIMIT", 0.13, 0.13)?;
            words(&mut px, &mph(v).to_string(), 0.36, -0.14)?;
        }
        (Sign::Limit(v), _) => {
            px.fill(tiny_skia::Color::from_rgba8(RED[0], RED[1], RED[2], 255));
            polygon(&mut px, &shape(0.78), WHITE);
            let n = if how == (Manner::European { mph: true }) { mph(v) } else { v }.to_string();
            words(&mut px, &n, if n.len() > 2 { 0.22 } else { 0.31 }, if how == Manner::Latin { 0.03 } else { 0.0 })?;
            if how == Manner::Latin {
                words(&mut px, "km/h", 0.075, -0.155)?;
            }
        }
        (Sign::Hump, how) => {
            let warn = matches!(how, Manner::European { .. });
            let (edge, ground) = if warn { (RED, WHITE) } else { (BLACK, YELLOW) };
            px.fill(tiny_skia::Color::from_rgba8(ground[0], ground[1], ground[2], 255));
            if warn {
                px.fill(tiny_skia::Color::from_rgba8(edge[0], edge[1], edge[2], 255));
                polygon(&mut px, &shape(0.72), ground);
            } else {
                polygon(&mut px, &shape(0.95), edge);
                polygon(&mut px, &shape(0.88), ground);
            }
            // (the road with a hump on it)
            let (y, half, up) = if warn { (-0.13, 0.19, 0.12) } else { (-0.07, 0.24, 0.16) };
            let mut b = PathBuilder::new();
            let p = |x: f32, z: f32| at(Vec2::new(x, z));
            b.move_to(p(-half, y).0, p(-half, y).1);
            b.line_to(p(-half * 0.6, y).0, p(-half * 0.6, y).1);
            let (c0, c1, e) = (p(-half * 0.35, y + up * 1.3), p(half * 0.35, y + up * 1.3), p(half * 0.6, y));
            b.cubic_to(c0.0, c0.1, c1.0, c1.1, e.0, e.1);
            b.line_to(p(half, y).0, p(half, y).1);
            b.line_to(p(half, y - 0.045).0, p(half, y - 0.045).1);
            b.line_to(p(-half, y - 0.045).0, p(-half, y - 0.045).1);
            b.close();
            px.fill_path(&b.finish()?, &paint(BLACK), FillRule::Winding, Transform::identity(), None);
        }
    }
    image::RgbaImage::from_raw(BOARD_PX, BOARD_PX, px.take())
}

/// A sign on its post, its board facing -y (toward who drives +y).
fn sign_source(sign: Sign, how: Manner, texture: &str) -> Source {
    const HIGH: f32 = 2.45;
    let pts = outline(sign, how);
    let n = pts.len() as u32;
    let mut m = Mesh::default();
    for y in [-0.045f32, -0.035] {
        m.positions.extend(pts.iter().map(|p| Vec3::new(p.x, y, HIGH + p.y)));
    }
    let uv: Vec<Vec2> = pts.iter().map(|p| Vec2::new(p.x / BOARD + 0.5, 0.5 - p.y / BOARD)).collect();
    m.faces.push(Face::new((0..n).collect(), uv, 0));
    m.faces.push(Face::new((n..2 * n).rev().collect(), vec![Vec2::ZERO; n as usize], 1));
    let mut post = Primitive::Cylinder { radius: 0.03, height: HIGH + 0.3, segments: 10 }.build();
    post.transform(Mat4::IDENTITY);
    for f in &mut post.faces {
        (f.smooth, f.material) = (true, 1);
    }
    let face = Material { name: "Sign".into(), color: [1.0; 4], texture: Some(texture.into()), ..Default::default() };
    Source {
        name: "Traffic sign".into(),
        model: Model { parts: vec![Part::new("Board", m), Part::new("Post", post)], materials: vec![face, Material::colored("Post", [0.55, 0.56, 0.57, 1.0])] },
        ..Default::default()
    }
}

/// The object of a sign, made once.
pub fn sign_object(roots: &Roots, sign: Sign, region: Region) -> anyhow::Result<String> {
    let how = manner(region);
    let look = match how {
        Manner::Latin => "L",
        Manner::American => "A",
        Manner::European { mph: true } => "B",
        Manner::European { mph: false } => "E",
    };
    let name = match sign {
        Sign::Limit(v) => format!("Limit_{v}{look}"),
        Sign::Hump => format!("Hump_{look}"),
    };
    let rel = format!("Sceneryobjects\\Tramo\\Props\\TrafficSign\\{name}\\TrafficSign_{name}.sco");
    let file = format!("sign_{name}.png");
    once(roots, rel, &file, || sign_picture(sign, how), || sign_source(sign, how, &file))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYWHERE: [Region; 4] = [Region::LatinAmerica, Region::NorthAmerica, Region::British, Region::CentralEurope];

    #[test]
    fn a_hump_is_as_high_as_the_rules_say_and_its_edges_are_in_the_road() {
        for (kind, length) in [(HumpKind::Bump, 1.5), (HumpKind::Hump, 3.7), (HumpKind::Table, 7.0)] {
            let m = hump_mesh(kind, 6.0, length);
            let top = m.positions.iter().map(|p| p.z).fold(f32::MIN, f32::max);
            assert!((top - height(kind)).abs() < 1e-4, "{kind:?}: {top}");
            for p in m.positions.iter().filter(|p| p.x.abs() > 2.99 || p.y.abs() > length * 0.5 - 0.01) {
                assert!(p.z <= 0.0, "{kind:?}: an edge stands {} over the road", p.z);
            }
            // every face is turned up: seen, and driven on
            for f in &m.faces {
                let p: Vec<Vec3> = f.verts.iter().map(|v| m.positions[*v as usize]).collect();
                assert!((p[1] - p[0]).cross(p[2] - p[0]).z > 0.0);
            }
        }
    }

    #[test]
    fn humps_and_signs_are_written_once_and_read_back() {
        let dir = std::env::temp_dir().join(format!("tramo-calm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let roots = Roots { omsi: dir.join("omsi"), content: dir.join("content") };
        for region in EVERYWHERE {
            let h = Hump { street: 0, along: 0.0, at: DVec2::ZERO, kind: HumpKind::Table, crossing: true };
            let rel = hump_object(&roots, &h, 6.72, region).unwrap();
            assert_eq!(rel, hump_object(&roots, &h, 6.68, region).unwrap(), "one for every tenth of a metre");
            let path = roots.resolve(&rel);
            assert!(std::fs::read_to_string(&path).unwrap().contains("[surface]"));
            assert_eq!(omsi_scenery::sco::SceneryObject::load(&path).unwrap().model.meshes.len(), 1);
            for sign in [Sign::Limit(40), Sign::Limit(110), Sign::Hump] {
                let rel = sign_object(&roots, sign, region).unwrap();
                assert_eq!(omsi_scenery::sco::SceneryObject::load(&roots.resolve(&rel)).unwrap().model.meshes.len(), 2);
                assert!(!crate::plan::names::is_street_sign(&rel), "no street's name");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn two_humps_where_a_raised_median_parts_the_roadways() {
        use rn::section::{Median, Section};
        let none = rn::section::Side::default();
        let one = Section {
            lanes_fwd: 1,
            lanes_back: 1,
            lane_width: 3.5,
            median: Median::None,
            median_width: 0.0,
            sides: [none; 2],
            bus: [0; 2],
            surface: rn::section::Surface::Asphalt,
            markings: Default::default(),
            style: String::new(),
        };
        assert_eq!(across(&one).len(), 1);
        assert!((across(&one)[0].1 - 6.7).abs() < 1e-6 && across(&one)[0].0.abs() < 1e-6);
        let two = Section { lanes_fwd: 2, lanes_back: 2, lane_width: 3.5, median: Median::Kerbed, median_width: 3.0, ..one.clone() };
        let a = across(&two);
        assert_eq!(a.len(), 2);
        assert!((a[1].0 - 5.0).abs() < 1e-6 && (a[1].1 - 6.7).abs() < 1e-6, "{a:?}");
        assert!((a[0].0 + 5.0).abs() < 1e-6);
    }
}
