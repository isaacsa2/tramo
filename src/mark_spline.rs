//! Painted lines for the junction editor: a thin spline whose texture is a line with a
//! transparent background (`[matl_alpha]`), written into `Splines\Tramo\marks\` so it is laid
//! along a line, an arc or a curve like any spline type, over the asphalt.
//!
//! The ribbon is as wide as its paint needs; the texture runs once across it and repeats along it
//! (`dash + gap` metres, or one metre for a solid line), so a dashed line goes on unbroken.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::road_maker::{WHITE, YELLOW};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaintStyle {
    Solid,
    Dashed,
    Double,
    SolidDashed,
    /// Bars across the piece, as a pedestrian crossing: `width` is how far it reaches along the
    /// road, `dash` the bar, `gap` the space between bars.
    Zebra,
    /// Slanted bars between two edge lines (an area no one drives on), `width` across.
    Hatch,
}

impl PaintStyle {

    fn key(self) -> &'static str {
        match self {
            PaintStyle::Solid => "solid",
            PaintStyle::Dashed => "dashed",
            PaintStyle::Double => "double",
            PaintStyle::SolidDashed => "soliddashed",
            PaintStyle::Zebra => "zebra",
            PaintStyle::Hatch => "hatch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paint {
    pub style: PaintStyle,
    pub color: [u8; 3],
    /// A line's width (m), each line of a double one; for a crossing, how far it reaches.
    pub width: f32,
    /// A dashed line's dash, or a crossing's bar (m).
    pub dash: f32,
    /// The space after a dash or a bar (m).
    pub gap: f32,
}

impl Default for Paint {
    fn default() -> Self {
        Paint { style: PaintStyle::Solid, color: WHITE, width: 0.12, dash: 3.0, gap: 6.0 }
    }
}

impl Paint {
    /// A stop line: one wide solid line across the lane.
    #[cfg(test)]
    pub fn stop_line() -> Paint {
        Paint { style: PaintStyle::Solid, color: WHITE, width: 0.4, ..Default::default() }
    }

    /// A pedestrian crossing: 0.5 m bars, 0.5 m apart, 3 m deep.
    #[cfg(test)]
    pub fn crossing() -> Paint {
        Paint { style: PaintStyle::Zebra, color: WHITE, width: 3.0, dash: 0.5, gap: 0.5 }
    }

    #[cfg(test)]
    pub fn yellow(mut self) -> Paint {
        self.color = YELLOW;
        self
    }

    /// The paint with sizes a texture can hold.
    fn clean(&self) -> Paint {
        let mut p = *self;
        p.width = (p.width.clamp(0.05, 6.0) * 100.0).round() / 100.0;
        p.dash = (p.dash.clamp(0.1, 20.0) * 10.0).round() / 10.0;
        p.gap = (p.gap.clamp(0.1, 30.0) * 10.0).round() / 10.0;
        p
    }

    /// The gap between the two lines of a double line, and the ribbon's margin (m).
    const SPLIT: f32 = 0.1;
    const MARGIN: f32 = 0.04;

    /// The ribbon's width across (m).
    pub(crate) fn ribbon(&self) -> f32 {
        match self.style {
            PaintStyle::Solid | PaintStyle::Dashed => self.width + 2.0 * Self::MARGIN,
            PaintStyle::Double | PaintStyle::SolidDashed => 2.0 * self.width + Self::SPLIT + 2.0 * Self::MARGIN,
            PaintStyle::Zebra | PaintStyle::Hatch => self.width,
        }
    }

    /// How far along the texture runs before it repeats (m).
    pub(crate) fn period(&self) -> f32 {
        match self.style {
            PaintStyle::Solid | PaintStyle::Double => 1.0,
            _ => self.dash + self.gap,
        }
    }

    /// The name it is written under: the same paint is the same file.
    pub fn stem(&self) -> String {
        let p = self.clean();
        let c = p.color;
        format!("mark_{}_{:02x}{:02x}{:02x}_w{}_d{}_g{}", p.style.key(), c[0], c[1], c[2], (p.width * 100.0).round() as i32, (p.dash * 10.0).round() as i32, (p.gap * 10.0).round() as i32)
    }

    /// What it is called in the catalogue.
    pub fn title(&self) -> String {
        let p = self.clean();
        let what = match p.style {
            PaintStyle::Solid => "solid line",
            PaintStyle::Dashed => "dashed line",
            PaintStyle::Double => "double line",
            PaintStyle::SolidDashed => "solid and dashed line",
            PaintStyle::Zebra => "crossing",
            PaintStyle::Hatch => "hatching",
        };
        let colour = if p.color == YELLOW { "yellow" } else if p.color == WHITE { "white" } else { "painted" };
        format!("Marking: {colour} {what}, {:.0} cm", p.width * 100.0)
    }

    /// The picture: the paint on a transparent ground, across the ribbon (columns) and along
    /// its period (rows, the first row where the period starts).
    pub fn picture(&self) -> image::RgbaImage {
        let p = self.clean();
        let (w, h) = (256usize, 256usize);
        let rib = p.ribbon();
        let period = p.period();
        let mut img = image::RgbaImage::from_pixel(w as u32, h as u32, image::Rgba([p.color[0], p.color[1], p.color[2], 0]));
        // a span across the ribbon (m from its left edge), and whether the row is inside the dash
        let mut lines: Vec<(f32, f32, bool)> = Vec::new();
        let m = Self::MARGIN;
        match p.style {
            PaintStyle::Solid => lines.push((m, m + p.width, false)),
            PaintStyle::Dashed => lines.push((m, m + p.width, true)),
            PaintStyle::Double => {
                lines.push((m, m + p.width, false));
                lines.push((m + p.width + Self::SPLIT, m + 2.0 * p.width + Self::SPLIT, false));
            }
            PaintStyle::SolidDashed => {
                lines.push((m, m + p.width, false));
                lines.push((m + p.width + Self::SPLIT, m + 2.0 * p.width + Self::SPLIT, true));
            }
            PaintStyle::Zebra => lines.push((0.0, rib, true)),
            PaintStyle::Hatch => {
                lines.push((0.0, 0.12, false));
                lines.push((rib - 0.12, rib, false));
                for (x, y, px) in img.enumerate_pixels_mut() {
                    // (45°, a whole period on from one end of the picture to the other)
                    let at = (y as f32 + 0.5) / h as f32 * period + (x as f32 + 0.5) / w as f32 * rib;
                    if at.rem_euclid(period) < p.dash {
                        px.0[3] = 245;
                    }
                }
            }
        }
        for (lo, hi, dashed) in lines {
            let (a, b) = (lo / rib * w as f32, hi / rib * w as f32);
            for px in (a.floor().max(0.0) as usize)..(b.ceil().max(0.0) as usize).min(w) {
                let cover = (b.min(px as f32 + 1.0) - a.max(px as f32)).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                for py in 0..h {
                    if dashed {
                        // soft ends of a dash, a row's coverage of the dash
                        let (r0, r1) = (py as f32 / h as f32 * period, (py as f32 + 1.0) / h as f32 * period);
                        let on = (p.dash.min(r1) - r0.max(0.0)).clamp(0.0, r1 - r0) / (r1 - r0);
                        if on <= 0.0 {
                            continue;
                        }
                        img.get_pixel_mut(px as u32, py as u32).0[3] = (255.0 * cover * on * 0.96) as u8;
                    } else {
                        let a = &mut img.get_pixel_mut(px as u32, py as u32).0[3];
                        *a = (*a).max((255.0 * cover * 0.96) as u8);
                    }
                }
            }
        }
        img
    }

    /// The `.sli` text.
    pub fn sli(&self) -> String {
        let p = self.clean();
        ribbon_sli(&p.title(), &p.stem(), p.ribbon(), p.period())
    }

    /// Write it into the content folder (the spline and its texture); returns its relative
    /// path (`Splines\Tramo\marks\<name>.sli`).
    pub fn write(&self, content: &Path) -> anyhow::Result<String> {
        write_files(content, &self.stem(), &self.sli(), &self.picture())
    }
}

/// Whether a spline type is one of these painted lines or signs.
pub fn is_mark(rel: &str) -> bool {
    rel.replace('/', "\\").to_lowercase().starts_with("splines\\tramo\\marks\\")
}

/// A ribbon `wide` metres across with the picture `stem` once across it and once every `period`
/// metres along it.
fn ribbon_sli(title: &str, stem: &str, wide: f32, period: f32) -> String {
    let (hw, v) = (wide / 2.0, 1.0 / period);
    let mut s = format!("File created with Tramo\n\n[friendlyname]\n{title}\n\n[texture]\n{stem}.tga\n\n[matl_alpha]\n2\n\n");
    // (a wide one in two halves: one face from side to side is what tells a road, which others
    // join and cross with junctions)
    let halves: &[[(f32, u8); 2]] = if wide > 0.9 { &[[(-1.0, 0), (0.0, 1)], [(0.0, 1), (1.0, 2)]] } else { &[[(-1.0, 0), (1.0, 2)]] };
    for half in halves {
        s += "[profile]\n0\n\n";
        for (x, u) in half {
            s += &format!("[profilepnt]\n{:.3}\n0\n{}\n{v:.4}\n\n", x * hw, *u as f32 / 2.0);
        }
    }
    s
}

fn write_files(content: &Path, stem: &str, sli: &str, picture: &image::RgbaImage) -> anyhow::Result<String> {
    let dir = content.join("Splines").join("Tramo").join("marks");
    let tex = dir.join("texture");
    std::fs::create_dir_all(&tex)?;
    picture.save(tex.join(format!("{stem}.tga")))?;
    crate::doc::safe::write_atomic(&dir.join(format!("{stem}.sli")), &omsi_cfg::encode_text(&sli.replace('\n', "\r\n")))?;
    Ok(format!("Splines\\Tramo\\marks\\{stem}.sli"))
}

/// A sign painted once in a lane, its foot where the spline starts.
#[derive(Debug, Clone, PartialEq)]
pub enum Stamp {
    /// Which ways the lane leads: left, straight on, right.
    Arrow([bool; 3]),
    Word(String),
}

impl Stamp {
    /// How wide and how long it is (m).
    pub fn size(&self) -> (f32, f32) {
        match self {
            Stamp::Arrow(_) => (2.2, 5.0),
            Stamp::Word(_) => (2.4, 3.2),
        }
    }

    fn stem(&self, c: [u8; 3]) -> String {
        let what = match self {
            Stamp::Arrow(w) => format!("arrow_{}", ["l", "s", "r"].iter().zip(w).filter(|(_, on)| **on).map(|(n, _)| *n).collect::<String>()),
            // (any letters, in a name of plain ones)
            Stamp::Word(t) => format!("word_{}", t.bytes().map(|b| format!("{b:02x}")).collect::<String>()),
        };
        format!("mark_{what}_{:02x}{:02x}{:02x}", c[0], c[1], c[2])
    }

    /// The picture, its foot at the first row (None: nothing to paint).
    fn picture(&self, c: [u8; 3]) -> Option<image::RgbaImage> {
        let (w, l) = self.size();
        let mut img = image::RgbaImage::from_pixel(256, 512, image::Rgba([c[0], c[1], c[2], 0]));
        match self {
            Stamp::Arrow([left, straight, right]) => {
                let parts = crate::junction::arrow_shape(crate::junction::Turns { left: *left, straight: *straight, right: *right }, l as f64 - 0.1, w as f64 / 2.0);
                if parts.is_empty() {
                    return None;
                }
                let inside = |q: glam::DVec2| parts.iter().any(|part| {
                    let side = |i: usize| (part[(i + 1) % part.len()] - part[i]).perp_dot(q - part[i]);
                    (0..part.len()).all(|i| side(i) >= 0.0) || (0..part.len()).all(|i| side(i) <= 0.0)
                });
                for (x, y, px) in img.enumerate_pixels_mut() {
                    // (four looks at each texel: soft edges)
                    let n = [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].into_iter().filter(|(dx, dy)| inside(glam::DVec2::new(((x as f64 + dx) / 256.0 - 0.5) * w as f64, (y as f64 + dy) / 512.0 * l as f64))).count();
                    px.0[3] = (n * 61) as u8;
                }
            }
            Stamp::Word(t) => {
                let (m, ..) = crate::road_strips::mask(&crate::road_strips::Sign::Word(t.trim().to_string()), 3.4).filter(|_| !t.trim().is_empty())?;
                for (x, y, px) in img.enumerate_pixels_mut() {
                    let (mx, my) = (x * m.width() / 256, (511 - y) * m.height() / 512);
                    px.0[3] = m.pixel(mx, my).map_or(0, |q| (q.alpha() as u32 * 245 / 255) as u8);
                }
            }
        }
        Some(img)
    }

    /// Write it into the content folder, as [`Paint::write`].
    pub fn write(&self, content: &Path, color: [u8; 3]) -> anyhow::Result<String> {
        let picture = self.picture(color).ok_or_else(|| anyhow::anyhow!("nothing to paint"))?;
        let stem = self.stem(color);
        let title = match self {
            Stamp::Arrow(_) => "Marking: arrow".to_string(),
            Stamp::Word(t) => format!("Marking: {}", t.trim()),
        };
        let (w, l) = self.size();
        write_files(content, &stem, &ribbon_sli(&title, &stem, w, l), &picture)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dashed_line_is_painted_in_its_dash_only() {
        let p = Paint { style: PaintStyle::Dashed, width: 0.2, dash: 3.0, gap: 3.0, ..Default::default() };
        let img = p.picture();
        let mid = img.width() / 2;
        // the first half of the period is the dash, the second the gap
        assert!(img.get_pixel(mid, 20).0[3] > 200);
        assert_eq!(img.get_pixel(mid, 200).0[3], 0);
        // the ribbon's margin is clear
        assert_eq!(img.get_pixel(1, 20).0[3], 0);
    }

    #[test]
    fn a_double_line_has_a_gap_between_its_lines_and_a_crossing_has_bars() {
        let img = Paint { style: PaintStyle::Double, width: 0.12, ..Default::default() }.picture();
        let row = |x: u32| img.get_pixel(x, 40).0[3];
        assert!(row(40) > 200 && row(img.width() - 40) > 200);
        assert_eq!(row(img.width() / 2), 0);
        let z = Paint::crossing().picture();
        assert!(z.get_pixel(128, 20).0[3] > 200);
        assert_eq!(z.get_pixel(128, 200).0[3], 0);
        assert!(z.get_pixel(3, 20).0[3] > 200, "a bar reaches the ribbon's edge");
    }

    #[test]
    fn hatching_runs_on_without_a_seam_and_has_its_edges() {
        let p = Paint { style: PaintStyle::Hatch, width: 2.0, dash: 0.4, gap: 1.2, ..Default::default() };
        let img = p.picture();
        let on = |x: u32, y: u32| img.get_pixel(x, y).0[3] > 100;
        assert!((0..256).all(|y| on(2, y) && on(253, y)));
        let middle = (0..256).filter(|y| on(128, *y)).count();
        assert!((50..80).contains(&middle), "a quarter of it is painted: {middle}");
        // (the last row goes on in the first: each bar moves a texel or two a row)
        assert!((20..236).filter(|x| on(*x, 255) != on(*x, 0)).count() <= 6);
    }

    #[test]
    fn an_arrow_points_ahead_and_a_word_has_its_letters() {
        let a = Stamp::Arrow([false, true, true]).picture(WHITE).unwrap();
        let on = |img: &image::RgbaImage, x: u32, y: u32| img.get_pixel(x, y).0[3] > 100;
        let wide = |y: u32| (0..256).filter(|x| on(&a, *x, y)).count();
        assert!(wide(20) > 0 && wide(380) > 2 * wide(20), "the head is past the shaft");
        assert!((140..256).any(|x| on(&a, x, 230)) && !(0..110).any(|x| on(&a, x, 230)), "it branches off to the right only");
        assert!(Stamp::Arrow([false; 3]).picture(WHITE).is_none());
        assert!(Stamp::Word("  ".into()).picture(WHITE).is_none());
        let t = Stamp::Word("T".into()).picture(WHITE).unwrap();
        let wide = |y: u32| (0..256).filter(|x| on(&t, *x, y)).count();
        assert!(wide(470) > 2 * wide(100), "its bar is away from its reader");
    }

    /// A wide marking is not taken for a road by what joins roads.
    #[test]
    fn a_wide_marking_is_no_road() {
        let dir = std::env::temp_dir().join(format!("tramo-wide-marks-{}", std::process::id()));
        let rel = Paint::crossing().write(&dir).unwrap();
        assert!(is_mark(&rel));
        let def = omsi_scenery::Spline::load(&dir.join(rel.replace('\\', "/"))).unwrap();
        let m = crate::assets::SplineModel { def, materials: Vec::new(), half_width: 1.5, extra: Vec::new() };
        assert!(!m.joinable());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_same_paint_is_the_same_file_and_the_spline_reads_back() {
        let p = Paint::stop_line();
        assert_eq!(p.stem(), Paint::stop_line().stem());
        assert_ne!(p.stem(), Paint::stop_line().yellow().stem());
        let dir = std::env::temp_dir().join(format!("tramo-marks-{}", std::process::id()));
        let rel = p.write(&dir).unwrap();
        let sli = omsi_scenery::Spline::load(&dir.join(rel.replace('\\', "/"))).unwrap();
        assert_eq!(sli.textures[0].alpha, 2);
        assert_eq!(sli.profiles[0].points.len(), 2);
        assert!((sli.profiles[0].points[1].x - 0.24).abs() < 1e-3, "{}", sli.profiles[0].points[1].x);
        assert!(dir.join("Splines/Tramo/marks/texture").join(format!("{}.tga", p.stem())).is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
