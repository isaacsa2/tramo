//! How high the laid roads' surfaces lie, for what stands on them: a bench on a footway, a
//! lamp on a bridge, a car in its bay.

use std::collections::HashMap;

use glam::DVec2;
use omsi_geometry::SplineCurve;
use omsi_scenery::sli::HeightProfile;

const CELL: f64 = 32.0;

struct Piece {
    street: usize,
    curve: SplineCurve,
    mirror: bool,
    profile: Vec<HeightProfile>,
}

#[derive(Default)]
pub struct RoadTop {
    pieces: Vec<Piece>,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

fn cell(p: DVec2) -> (i64, i64) {
    ((p.x / CELL).floor() as i64, (p.y / CELL).floor() as i64)
}

impl RoadTop {
    /// A laid piece of a street with its type's height profiles.
    pub fn add(&mut self, street: usize, curve: SplineCurve, mirror: bool, profile: &[HeightProfile]) {
        let reach = profile.iter().map(|h| h.x0.abs().max(h.x1.abs()) as f64).fold(0.0, f64::max);
        let i = self.pieces.len();
        let steps = (curve.length / 8.0).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let p = curve.point_at(curve.length * k as f64 / steps as f64).truncate();
            let (a, b) = (cell(p - DVec2::splat(reach + 4.0)), cell(p + DVec2::splat(reach + 4.0)));
            for x in a.0..=b.0 {
                for y in a.1..=b.1 {
                    let v = self.cells.entry((x, y)).or_default();
                    if v.last() != Some(&i) {
                        v.push(i);
                    }
                }
            }
        }
        self.pieces.push(Piece { street, curve, mirror, profile: profile.to_vec() });
    }

    /// How high the surface is at a place (None: no road there), on `street` when it is said.
    pub fn at(&self, p: DVec2, street: Option<usize>) -> Option<f64> {
        let mut best: Option<(f64, f64)> = None;
        for piece in self.cells.get(&cell(p))?.iter().map(|i| &self.pieces[*i]).filter(|q| street.is_none_or(|s| s == q.street)) {
            let Some((s, x)) = along(&piece.curve, p) else { continue };
            let x = if piece.mirror { -x } else { x } as f32;
            // (where two meet, a kerb's foot and its top, the higher one is stood on)
            let h = piece.profile.iter().filter(|h| x >= h.x0.min(h.x1) - 0.05 && x <= h.x0.max(h.x1) + 0.05).map(|h| h.z0 + (h.z1 - h.z0) * ((x - h.x0) / (h.x1 - h.x0)).clamp(0.0, 1.0)).fold(f32::MIN, f32::max);
            if h > f32::MIN && best.is_none_or(|b| (x.abs() as f64) < b.0) {
                best = Some((x.abs() as f64, piece.curve.height_at(s) + h as f64));
            }
        }
        best.map(|b| b.1)
    }
}

/// How far along a curve a place is, and how far to its right (None: before or past it).
fn along(c: &SplineCurve, p: DVec2) -> Option<(f64, f64)> {
    let mut s = 0.0;
    let mut near = f64::MAX;
    let steps = (c.length / 4.0).ceil().max(1.0) as usize;
    for k in 0..=steps {
        let at = c.length * k as f64 / steps as f64;
        let d = c.point_at(at).truncate().distance_squared(p);
        if d < near {
            (near, s) = (d, at);
        }
    }
    let mut off = DVec2::ZERO;
    let mut dir = DVec2::Y;
    for _ in 0..4 {
        off = p - c.point_at(s).truncate();
        dir = SplineCurve::dir(c.heading_at(s));
        s += off.dot(dir);
    }
    (s > -0.3 && s < c.length + 0.3).then_some((s.clamp(0.0, c.length), off.dot(DVec2::new(dir.y, -dir.x))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_the_footway_on_the_roadway_and_beside() {
        let c = SplineCurve::from_map(&omsi_map::MapSpline { pos: [100.0, 50.0, 7.0], heading: 90.0, length: 40.0, grad_start: 10.0, grad_end: 10.0, ..Default::default() }, DVec2::ZERO);
        let h = |x0: f32, x1: f32, z: f32| HeightProfile { x0, x1, z0: z, z1: z };
        let mut t = RoadTop::default();
        t.add(3, c, false, &[h(-3.5, 3.5, 0.1), h(3.5, 6.0, 0.25)]);
        // (heading east: its right is south; it climbs a metre in ten)
        assert!((t.at(DVec2::new(110.0, 50.0), None).unwrap() - 8.1).abs() < 0.02);
        assert!((t.at(DVec2::new(110.0, 45.0), Some(3)).unwrap() - 8.25).abs() < 0.02);
        assert!(t.at(DVec2::new(110.0, 55.0), None).is_none(), "no footway there");
        assert!(t.at(DVec2::new(110.0, 45.0), Some(4)).is_none(), "another street's");
        assert!(t.at(DVec2::new(145.0, 50.0), None).is_none(), "past its end");
    }
}
