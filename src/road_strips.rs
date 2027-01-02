//! What a roadway has besides lines along it: cycle lanes, parking bays and the buses' lanes,
//! painted into its road type's picture (`crate::road_maker`).

use serde::{Deserialize, Serialize};
use tiny_skia::{FillRule, Paint, Pixmap, Transform};

/// A symbol or word on a lane, as its drivers read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Sign {
    Bike,
    Word(String),
}

/// A row of parking bays: how far along the kerb each runs (m), and how much farther along
/// its kerb end lies than its lane end for each metre across (0: bays square to the road).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bays {
    pub step: f32,
    pub slant: f32,
}

/// A strip of the roadway from `lane` to `kerb` (m across from the road type's middle, the
/// side the traffic drives by first; for a lane its left and right edge).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Strip {
    pub lane: f32,
    pub kerb: f32,
    pub fill: Option<[u8; 3]>,
    pub bays: Option<Bays>,
    pub sign: Option<Sign>,
    /// Its traffic goes the way the road is drawn.
    pub with: bool,
}

/// Every bay length divides this (m): the picture's length on a road with bays.
const BAY_ROUND: f32 = 16.5;
/// How far apart signs on a lane stand (m).
const SIGN_EVERY: f32 = 33.0;

/// How much of the road one picture must hold for these strips (None: it is all the same).
pub fn period(strips: &[Strip]) -> Option<f32> {
    if strips.iter().any(|s| s.sign.is_some()) {
        Some(SIGN_EVERY)
    } else {
        strips.iter().any(|s| s.bays.is_some()).then_some(BAY_ROUND)
    }
}

/// Paint the strips on a roadway's picture that holds `len` metres along (its rows) and has
/// `u` of its width at a place across (m).
pub fn paint(img: &mut image::RgbaImage, strips: &[Strip], len: f32, u: impl Fn(f32) -> f32) {
    let (w, h) = (img.width(), img.height());
    for s in strips {
        let (lo, hi) = (s.lane.min(s.kerb), s.lane.max(s.kerb));
        let (a, b) = (u(lo) * w as f32, u(hi) * w as f32);
        if b - a < 1.0 {
            continue;
        }
        let deep = hi - lo;
        let sign = s.sign.as_ref().and_then(|g| mask(g, deep));
        for px in (a.floor().max(0.0) as u32)..(b.ceil() as u32).min(w) {
            let cover = ((px as f32 + 1.0).min(b) - (px as f32).max(a)).clamp(0.0, 1.0);
            let x = lo + ((px as f32 + 0.5 - a) / (b - a)).clamp(0.0, 1.0) * deep;
            // (from the lane's edge to the kerb: 0..1)
            let t = (x - s.lane) / (s.kerb - s.lane);
            for py in 0..h {
                let y = (py as f32 + 0.5) / h as f32 * len;
                let p = img.get_pixel_mut(px, py);
                if let Some(c) = s.fill {
                    blend(p, c, 0.8 * cover);
                }
                if let Some(bay) = s.bays {
                    let along = y - (t - 0.5) * deep * bay.slant * if s.with { 1.0 } else { -1.0 };
                    let off = (along / bay.step - (along / bay.step).round()).abs() * bay.step;
                    let half = 0.06 * (1.0 + bay.slant * bay.slant).sqrt();
                    let k = (1.0 - (off - half) / (len / h as f32)).clamp(0.0, 1.0);
                    // (the line along the lane's edge, in dashes where one drives in)
                    let edge = (x - s.lane).abs() < 0.1;
                    blend(p, crate::road_maker::WHITE, if edge { 0.85 } else { 0.85 * k } * cover);
                }
                if let Some((m, mw, ml)) = &sign {
                    // (its middle at the middle of the picture, its top away from its reader)
                    let (dx, dy) = (x - (lo + hi) * 0.5, y - len * 0.5);
                    let (dx, dy) = if s.with { (dx, dy) } else { (-dx, -dy) };
                    if dx.abs() < mw * 0.5 && dy.abs() < ml * 0.5 {
                        let (mx, my) = ((dx / mw + 0.5) * m.width() as f32, (0.5 - dy / ml) * m.height() as f32);
                        let v = m.pixel((mx as u32).min(m.width() - 1), (my as u32).min(m.height() - 1)).map_or(0, |q| q.alpha());
                        blend(p, crate::road_maker::WHITE, v as f32 / 255.0 * 0.92);
                    }
                }
            }
        }
    }
}

fn blend(p: &mut image::Rgba<u8>, c: [u8; 3], k: f32) {
    for i in 0..3 {
        p.0[i] = (p.0[i] as f32 + (c[i] as f32 - p.0[i] as f32) * k).round().clamp(0.0, 255.0) as u8;
    }
}

/// A sign drawn upright on a lane `lane` metres wide, and its size on the road (across,
/// along: drawn out, as it is read from a low seat).
pub(crate) fn mask(s: &Sign, lane: f32) -> Option<(Pixmap, f32, f32)> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    match s {
        Sign::Word(t) => {
            let px = 200.0;
            let (path, _) = crate::osm_map::text_path(crate::osm_map::font()?, t, px)?;
            let b = path.bounds();
            let (pw, ph) = ((b.width() + 24.0).ceil() as u32, (b.height() + 24.0).ceil() as u32);
            let mut m = Pixmap::new(pw, ph)?;
            let at = Transform::from_translate(12.0 - b.left(), 12.0 - b.top());
            m.fill_path(&path, &paint, FillRule::Winding, at, None);
            // (the interface's thin letters made as broad as road paint)
            let stroke = tiny_skia::Stroke { width: 14.0, ..Default::default() };
            m.stroke_path(&path, &paint, &stroke, at, None);
            Some((m, (lane * 0.72).min(2.6), 3.2))
        }
        Sign::Bike => {
            // (a bicycle from the side: 1.7 m long, 1.0 m high, 100 pixels to the metre)
            let mut m = Pixmap::new(190, 120)?;
            let stroke = tiny_skia::Stroke { width: 8.0, line_cap: tiny_skia::LineCap::Round, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
            let (rear, front, r) = ((38.0, 80.0), (152.0, 80.0), 32.0);
            let mut pb = tiny_skia::PathBuilder::new();
            pb.push_circle(rear.0, rear.1, r);
            pb.push_circle(front.0, front.1, r);
            for run in [&[(38.0, 80.0), (88.0, 80.0), (72.0, 38.0), (38.0, 80.0)][..], &[(74.0, 42.0), (134.0, 36.0), (88.0, 80.0)], &[(152.0, 80.0), (132.0, 22.0), (152.0, 18.0)], &[(58.0, 28.0), (84.0, 28.0)], &[(72.0, 38.0), (69.0, 28.0)]] {
                pb.move_to(run[0].0, run[0].1);
                for q in &run[1..] {
                    pb.line_to(q.0, q.1);
                }
            }
            m.stroke_path(&pb.finish()?, &paint, &stroke, Transform::identity(), None);
            let wide = (lane * 0.75).min(1.2);
            Some((m, wide, wide * 1.5))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: f32 = 33.0;

    /// A road 10 m wide of grey, `strips` on it; how light it is at a place (m).
    fn road(strips: &[Strip]) -> impl Fn(f32, f32) -> [u8; 3] + use<> {
        let mut img = image::RgbaImage::from_pixel(1000, 1650, image::Rgba([70, 70, 72, 255]));
        paint(&mut img, strips, LEN, |x| x / 10.0 + 0.5);
        move |x, y| {
            let p = img.get_pixel(((x / 10.0 + 0.5) * 1000.0) as u32, (y / LEN * 1650.0) as u32).0;
            [p[0], p[1], p[2]]
        }
    }

    #[test]
    fn bays_stand_where_the_parked_cars_do() {
        let bays = Bays { step: 3.3, slant: 1.0 };
        let at = road(&[Strip { lane: 1.0, kerb: 5.0, fill: None, bays: Some(bays), sign: None, with: true }]);
        // the middle of each bay is free, its edge painted there
        for k in 0..10 {
            assert_eq!(at(3.0, (k as f32 + 0.5) * 3.3)[0], 70, "bay {k}");
            assert!(k == 0 || at(3.0, k as f32 * 3.3)[0] > 180, "line {k}");
        }
        // the kerb end farther along by the slant, nothing painted beside the strip
        assert!(at(4.5, 3.3 + 1.5)[0] > 180 && at(1.5, 3.3 - 1.5)[0] > 180);
        assert_eq!(at(0.5, 3.3)[0], 70);
        assert!((period(&[Strip { lane: 1.0, kerb: 5.0, fill: None, bays: Some(bays), sign: None, with: true }]).unwrap() / 3.3).fract() < 1e-3);
    }

    #[test]
    fn a_word_is_read_by_the_lanes_own_drivers() {
        // an L: its foot is at the bottom, to the right of its stem
        let l = |with: bool| road(&[Strip { lane: -1.75, kerb: 1.75, fill: None, bays: None, sign: Some(Sign::Word("L".into())), with }]);
        let light = |f: &dyn Fn(f32, f32) -> [u8; 3], x: (f32, f32), y: (f32, f32)| {
            let mut n = 0;
            for i in 0..20 {
                for j in 0..20 {
                    n += (f(x.0 + (x.1 - x.0) * i as f32 / 20.0, y.0 + (y.1 - y.0) * j as f32 / 20.0)[0] > 150) as i32;
                }
            }
            n
        };
        let mid = LEN * 0.5;
        // with the road: the foot nearer its driver (less far along), the empty corner ahead right
        let f = l(true);
        assert!(light(&f, (0.2, 1.2), (mid - 1.6, mid - 0.8)) > 100);
        assert_eq!(light(&f, (0.2, 1.2), (mid + 0.2, mid + 1.4)), 0);
        // against it: all turned round
        let f = l(false);
        assert!(light(&f, (-1.2, -0.2), (mid + 0.8, mid + 1.6)) > 100);
        assert_eq!(light(&f, (-1.2, -0.2), (mid - 1.4, mid - 0.2)), 0);
    }

    #[test]
    fn a_cycle_lane_keeps_its_colour_and_has_its_bike() {
        let at = road(&[Strip { lane: 2.0, kerb: 3.8, fill: Some([150, 50, 40]), bays: None, sign: Some(Sign::Bike), with: true }]);
        let c = at(2.9, 2.0);
        assert!(c[0] > 120 && c[1] < 70);
        assert!((0..200).any(|k| at(2.9, LEN * 0.5 - 1.0 + k as f32 * 0.01)[1] > 180), "a white bicycle");
    }
}
