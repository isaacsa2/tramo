//! Where a road ends on either side, as it is drawn: a road type may be wider on one side
//! than on the other, its edges may lie higher or lower than its line, and the map leans it
//! (cant) and mirrors it. What brings the ground to a road goes by these edges.

use glam::{DVec2, DVec3};
use omsi_geometry::SplineCurve;
use omsi_map::MapSpline;

use crate::assets::SplineModel;
use crate::doc::Document;

/// A road further than this over (or under) the ground is a bridge (or a tunnel).
const OFF_GROUND: f64 = 3.0;

/// The two edges of what a spline type draws: metres right of its line, and height over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edges {
    pub left: (f64, f64),
    pub right: (f64, f64),
    /// How deep the surface between them lies under the straight line from edge to edge (a
    /// roadway between two footways).
    pub sag: f64,
    half_cant: f64,
}

/// A road: seen, and with a street lane or (its lanes laid apart as AI paths) a surface to
/// drive on. Not a track, a footway laid alone, a river or a wall.
pub fn is_road(m: &SplineModel) -> bool {
    let street = m.def.paths.iter().any(|p| p.kind == 0);
    m.joinable() && (street || (m.def.paths.is_empty() && !m.def.height_profiles.is_empty() && m.half_width > 2.5))
}

impl Edges {
    /// The edges of the faces that look up (a profile's points run from left to right there).
    pub fn of(m: &SplineModel) -> Option<Edges> {
        // (stray points far down and what hangs overhead are no surface)
        let faces: Vec<[(f64, f64); 2]> = (m.def.profiles.iter())
            .flat_map(|p| p.points.windows(2).map(|w| [(w[0].x as f64, w[0].z as f64), (w[1].x as f64, w[1].z as f64)]))
            .filter(|f| f[1].0 - f[0].0 > 1e-4 && f.iter().all(|q| (-8.0..2.0).contains(&q.1)))
            .collect();
        let left = faces.iter().map(|f| f[0]).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)))?;
        let right = faces.iter().map(|f| f[1]).min_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)))?;
        let line = |x: f64| left.1 + (right.1 - left.1) * (x - left.0) / (right.0 - left.0);
        let sag = faces.iter().flatten().map(|q| line(q.0) - q.1).fold(0.0, f64::max);
        Some(Edges { left, right, sag, half_cant: omsi_geometry::half_cant_width(&m.def) })
    }

    /// Its two edges on the map (left, right), about every metre along spline `s`.
    pub fn along(&self, s: &MapSpline, org: DVec2) -> Vec<(DVec3, DVec3)> {
        let c = SplineCurve { half_cant_width: self.half_cant, ..SplineCurve::from_map(s, org) };
        let (l, r) = if s.mirror { ((-self.right.0, self.right.1), (-self.left.0, self.left.1)) } else { (self.left, self.right) };
        let n = c.length.ceil().max(1.0) as usize;
        (0..=n)
            .map(|i| {
                let at = c.length * i as f64 / n as f64;
                (omsi_geometry::skewed_point(&c, at, l.0, l.1).0, omsi_geometry::skewed_point(&c, at, r.0, r.1).0)
            })
            .collect()
    }
}

/// Whether the road with these edges is a bridge or a tunnel somewhere along it.
pub fn off_ground(doc: &Document, along: &[(DVec3, DVec3)]) -> bool {
    along.iter().any(|(l, r)| [*l, *r, (*l + *r) / 2.0].iter().any(|p| doc.height_at(p.truncate()).is_some_and(|h| (h as f64 - p.z).abs() > OFF_GROUND)))
}
