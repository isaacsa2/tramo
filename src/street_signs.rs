//! Street name plates for the generated corners: one small object for each name, its picture
//! painted with the name as OpenStreetMap writes it, in the colours of the country.

use glam::{Mat4, Vec2, Vec3};
use tramo_mesh::primitives::Primitive;
use tramo_mesh::{Face, Material, Mesh, Model, Part};
use tramo_roadnet::Region;

use crate::editable::Source;
use crate::install::Roots;

/// A plate's size (m) and its picture's (px).
const PLATE: (f32, f32) = (0.92, 0.26);
const PICTURE: (u32, u32) = (512, 144);
/// How high a plate's middle hangs, and how far apart two on one post are.
pub const HEIGHT: f64 = 2.75;
pub const APART: f64 = 0.3;

/// (ground, writing) of the plates.
fn colours(region: Region) -> ([u8; 3], [u8; 3]) {
    match region {
        Region::PostSoviet | Region::LatinAmerica | Region::SouthernEurope => ([20, 62, 130], [255, 255, 255]),
        Region::NorthAmerica => ([0, 95, 66], [255, 255, 255]),
        _ => ([244, 244, 240], [18, 18, 20]),
    }
}

/// A name as a plate has it: the long words everybody shortens shortened.
pub fn on_plate(name: &str) -> String {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((first, rest)) = name.split_once(' ') else { return name };
    let short = match first.to_lowercase().as_str() {
        "avenida" => "Av.",
        "rua" => "R.",
        "travessa" => "Tv.",
        "praça" => "Pç.",
        "alameda" => "Al.",
        "rodovia" => "Rod.",
        "улица" => "ул.",
        "проспект" => "пр.",
        "переулок" => "пер.",
        _ => return name,
    };
    format!("{short} {rest}")
}

/// The name in one line, or two of about the same length when it is long.
fn lines(name: &str) -> Vec<String> {
    let n = name.chars().count();
    if n <= 18 {
        return vec![name.to_string()];
    }
    let words: Vec<&str> = name.split(' ').collect();
    (1..words.len())
        .map(|k| (words[..k].join(" "), words[k..].join(" ")))
        .min_by_key(|(a, b)| a.chars().count().max(b.chars().count()))
        .map_or_else(|| vec![name.to_string()], |(a, b)| vec![a, b])
}

/// The plate's picture.
fn picture(name: &str, region: Region) -> Option<image::RgbaImage> {
    use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};
    let (w, h) = (PICTURE.0 as f32, PICTURE.1 as f32);
    let (ground, ink) = colours(region);
    let mut px = Pixmap::new(PICTURE.0, PICTURE.1)?;
    px.fill(tiny_skia::Color::from_rgba8(ground[0], ground[1], ground[2], 255));
    let mut paint = Paint::default();
    paint.set_color_rgba8(ink[0], ink[1], ink[2], 255);
    paint.anti_alias = true;
    let frame = PathBuilder::from_rect(Rect::from_xywh(7.0, 7.0, w - 14.0, h - 14.0)?);
    px.stroke_path(&frame, &paint, &Stroke { width: 3.0, ..Default::default() }, Transform::identity(), None);
    let font = crate::osm_map::font()?;
    let text = lines(&on_plate(name));
    let room = (h - 34.0) / text.len() as f32;
    // (all lines of one size: the largest that fits)
    let measured: Vec<f32> = text.iter().map(|t| crate::osm_map::text_path(font, t, 100.0).map_or(1.0, |p| p.1)).collect();
    let widest = measured.iter().cloned().fold(1.0, f32::max);
    let size = (room * 0.98).min((w - 44.0) / widest * 100.0).min(84.0);
    for (i, t) in text.iter().enumerate() {
        let Some((path, wide)) = crate::osm_map::text_path(font, t, size) else { continue };
        let base = 17.0 + room * (i as f32 + 0.5) + size * 0.34;
        let at = Transform::from_translate((w - wide) * 0.5, base);
        px.fill_path(&path, &paint, FillRule::Winding, at, None);
        // (a little bolder: read from a bus's seat, not at arm's length)
        px.stroke_path(&path, &paint, &Stroke { width: size * 0.035, ..Default::default() }, at, None);
    }
    image::RgbaImage::from_raw(PICTURE.0, PICTURE.1, px.take())
}

/// The plate: thin, the picture on both faces (each read the right way round), along +x.
fn plate(texture: &str) -> Source {
    let (w, h, t) = (PLATE.0 * 0.5, PLATE.1 * 0.5, 0.008);
    let v = |x: f32, y: f32, z: f32| Vec3::new(x, y, z);
    let mut mesh = Mesh::default();
    // (from just beside its post outwards)
    let (l, r) = (0.05, 0.05 + 2.0 * w);
    mesh.positions = vec![v(l, -t, -h), v(r, -t, -h), v(r, -t, h), v(l, -t, h), v(l, t, -h), v(r, t, -h), v(r, t, h), v(l, t, h)];
    let uv = |flip: bool| {
        let (a, b) = if flip { (1.0, 0.0) } else { (0.0, 1.0) };
        vec![Vec2::new(a, 1.0), Vec2::new(b, 1.0), Vec2::new(b, 0.0), Vec2::new(a, 0.0)]
    };
    mesh.faces.push(Face::new(vec![0, 1, 2, 3], uv(false), 0));
    mesh.faces.push(Face::new(vec![5, 4, 7, 6], uv(false), 0));
    let rim = || vec![Vec2::ZERO; 4];
    for f in [[3, 2, 6, 7], [1, 0, 4, 5], [1, 5, 6, 2], [4, 0, 3, 7]] {
        mesh.faces.push(Face::new(f.to_vec(), rim(), 1));
    }
    let white = Material { name: "Plate".into(), color: [1.0; 4], texture: Some(texture.into()), ..Default::default() };
    Source { name: "Street sign".into(), model: Model { parts: vec![Part::new("Plate", mesh)], materials: vec![white, Material::colored("Rim", [0.6, 0.6, 0.6, 1.0])] }, ..Default::default() }
}

/// The post the plates of a corner hang on.
fn post() -> Source {
    let mut mesh = Primitive::Cylinder { radius: 0.035, height: HEIGHT as f32 + 0.3, segments: 12 }.build();
    mesh.transform(Mat4::IDENTITY);
    for f in &mut mesh.faces {
        f.smooth = true;
    }
    Source { name: "Street sign post".into(), model: Model { parts: vec![Part::new("Post", mesh)], materials: vec![Material::colored("Post", [0.55, 0.56, 0.57, 1.0])] }, ..Default::default() }
}

/// The post's object, made once.
pub fn post_object(roots: &Roots) -> anyhow::Result<String> {
    let rel = "Sceneryobjects\\Tramo\\Props\\StreetSign\\Post\\SignPost.sco".to_string();
    if !roots.resolve(&rel).is_file() {
        crate::editable::save(roots, &rel, &post())?;
    }
    Ok(rel)
}

/// The plate's object of a name (made once), as a map names it.
pub fn plate_object(roots: &Roots, name: &str, region: Region) -> anyhow::Result<String> {
    // (names that read alike without their accents have objects of their own)
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for b in name.bytes().chain([region as u8]) {
        hash = (hash ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    let stem: String = crate::editable::safe_name(name).chars().take(28).collect();
    let id = format!("{}_{:06x}", stem.trim_end_matches(['_', ' ', '.']), hash & 0xff_ffff);
    let rel = format!("Sceneryobjects\\Tramo\\Props\\StreetSign\\{id}\\StreetSign_{id}.sco");
    if !roots.resolve(&rel).is_file() {
        let file = format!("name_{id}.png");
        let picture = picture(name, region).ok_or_else(|| anyhow::anyhow!("no picture"))?;
        // (the picture first: a sign is never left without it)
        let dir = crate::editable::folder_of(roots, &rel).0.join("texture");
        std::fs::create_dir_all(&dir)?;
        picture.save(dir.join(&file))?;
        crate::editable::save(roots, &rel, &plate(&file))?;
    }
    Ok(rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plate_writes_the_name_as_its_country_does() {
        assert_eq!(on_plate("Avenida João Durval  Carneiro"), "Av. João Durval Carneiro");
        assert_eq!(on_plate("Rua Marechal Deodoro"), "R. Marechal Deodoro");
        assert_eq!(on_plate("Hauptstraße"), "Hauptstraße");
        assert_eq!(lines("Av. João Durval Carneiro"), ["Av. João", "Durval Carneiro"]);
        assert_eq!(lines("R. Barão"), ["R. Barão"]);
        // (every letter is in the font: none missing, none a box)
        let f = crate::osm_map::font().unwrap();
        use ab_glyph::Font;
        assert!("ãçéíóúâêôÃÇÉßäöüжщЯ".chars().all(|c| f.glyph_id(c).0 != 0));
        let p = picture("Avenida João Durval Carneiro", Region::LatinAmerica).unwrap();
        let ink = p.pixels().filter(|q| q.0[0] > 200).count();
        assert!(ink > 3_000 && ink < 30_000, "{ink}");
    }

    #[test]
    fn each_name_has_one_object_the_plan_reads_as_a_street_sign() {
        let dir = std::env::temp_dir().join(format!("om-plate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let roots = Roots { omsi: dir.join("omsi"), content: dir.join("content") };
        let a = plate_object(&roots, "Rua São José", Region::LatinAmerica).unwrap();
        assert_eq!(a, plate_object(&roots, "Rua São José", Region::LatinAmerica).unwrap());
        assert_ne!(a, plate_object(&roots, "Rua Sao Jose", Region::LatinAmerica).unwrap());
        assert!(crate::plan::names::is_street_sign(&a), "{a}");
        let sco = omsi_scenery::sco::SceneryObject::load(&roots.resolve(&a)).unwrap();
        assert_eq!(sco.model.meshes.len(), 1);
        assert_eq!(std::fs::read_dir(roots.resolve(&a).parent().unwrap().join("texture")).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
