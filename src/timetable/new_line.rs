//! A whole bus line made at once: its way there and back, its buses' days and their departures.
//! It comes beside the lines the map has, none of which is changed.

use omsi_timetable::{Tour, TourTrip};

use super::{Timetable, ALL_DAYS};
use crate::osm_lines::file_name;
use crate::stops::{pair_of, Found};

/// What a new line is made of. The times are minutes after midnight; of each pair the first is
/// the way there, the second the way back.
#[derive(Debug, Clone, PartialEq)]
pub struct NewLine {
    pub name: String,
    pub there: Vec<i64>,
    /// Empty: the line goes one way only, or round in a ring.
    pub back: Vec<i64>,
    pub minutes: [u32; 2],
    /// What the destination signs say.
    pub signs: [String; 2],
    /// A bus leaves the first stop from `first` to `last` (before it: past midnight), one
    /// `every` so many minutes, and waits `pause` minutes at each end.
    pub first: u32,
    pub last: u32,
    pub every: u32,
    pub pause: u32,
    /// The days it runs on (see [`ALL_DAYS`]).
    pub days: i32,
    /// The depot group its buses come from (none: no AI bus drives it).
    pub group: String,
}

impl Default for NewLine {
    fn default() -> NewLine {
        NewLine { name: String::new(), there: Vec::new(), back: Vec::new(), minutes: [10; 2], signs: Default::default(), first: 6 * 60, last: 22 * 60, every: 30, pause: 5, days: ALL_DAYS, group: String::new() }
    }
}

impl NewLine {
    /// Each bus's day: the trips it drives (0 there, 1 back) and when each leaves. As many
    /// buses as it takes for one to be back before its next turn.
    pub fn buses(&self) -> Vec<Vec<(usize, u32)>> {
        let two_way = self.back.len() >= 2;
        let last = if self.last < self.first { self.last + 24 * 60 } else { self.last };
        let every = self.every.max(1);
        let round = self.minutes[0] + self.pause + if two_way { self.minutes[1] + self.pause } else { 0 };
        let starts: Vec<u32> = (self.first..=last).step_by(every as usize).collect();
        let n = (round.div_ceil(every).max(1) as usize).min(starts.len());
        let mut out = vec![Vec::new(); n];
        for (k, t) in starts.into_iter().enumerate() {
            out[k % n].push((0, t));
            if two_way {
                out[k % n].push((1, t + self.minutes[0] + self.pause));
            }
        }
        out
    }

    /// The line put into the timetable: its name there (another when it was taken) and its
    /// trips', whose ways are still to be found (`reroute`). `serve`: how a bus serves a stop
    /// (`[profile_otherstopping]`). None with fewer than two stops.
    pub fn add_to(&self, tt: &mut Timetable, serve: impl Fn(i64) -> i32) -> Option<(String, Vec<String>)> {
        if self.there.len() < 2 {
            return None;
        }
        let name = tt.add_line(&file_name(&self.name));
        let mut trips = Vec::new();
        for (i, stops) in [&self.there, &self.back].into_iter().enumerate() {
            if stops.len() < 2 {
                continue;
            }
            let sign = self.signs[i].trim();
            let trip = tt.add_trip(&name, &file_name(&format!("{name}_{sign}")), stops.clone());
            if let Some(t) = tt.trip_mut(&trip) {
                t.terminus = sign.to_string();
                if let Some(p) = t.profiles.first_mut() {
                    p.factor = self.minutes[i].max(1) as f32;
                    p.other_stopping = stops.iter().enumerate().map(|(k, id)| (k as i32, serve(*id))).filter(|s| s.1 != 0).collect();
                }
            }
            trips.push(trip);
        }
        let tours = self.buses().into_iter().enumerate().map(|(n, day)| Tour {
            number: (n + 1).to_string(),
            ai_group: self.group.clone(),
            extra: self.days.to_string(),
            trips: day.into_iter().map(|(way, t)| TourTrip { trip: trips[way].clone(), profile: 0, departure: t as f32 }).collect(),
        });
        let tours: Vec<Tour> = tours.collect();
        tt.lines.iter_mut().find(|l| l.name == name)?.tours = tours;
        tt.touch_line(&name);
        Some((name, trips))
    }
}

/// The stops of the way back: each stop's pair across the road, from the last to the first; a
/// stop without one (a terminus, a narrow street) is called at again.
pub fn way_back(all: &[Found], there: &[i64]) -> Vec<i64> {
    let at = |id: i64| all.iter().find(|f| f.id == id).map(|f| f.at).unwrap_or_default();
    there.iter().rev().map(|&id| pair_of(all, id).into_iter().min_by(|a, b| (a.at - at(id)).length().total_cmp(&(b.at - at(id)).length())).map_or(id, |f| f.id)).collect()
}
