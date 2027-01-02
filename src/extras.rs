//! What openOMSI reads beside a map's `global.cfg` and OMSI 2 does not know: the map's radio
//! stations (`radio.cfg`), its climate (`openomsi_climate.cfg`), the places its live weather is
//! taken from (`openomsi_weather.cfg`), the people and events of careers made on it
//! (`openomsi-career.json`) and how its buses back out of dead-end bays (`crate::back_out`).
//! They are written with the map.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::back_out::{self, BackOut};
use crate::doc::safe::write_atomic;

pub const RADIO: &str = "radio.cfg";
pub const CLIMATE: &str = "openomsi_climate.cfg";
pub const WEATHER: &str = "openomsi_weather.cfg";
pub const CAREER: &str = "openomsi-career.json";

#[derive(Debug, Clone, PartialEq)]
pub struct Climate {
    /// Mean temperature of each month (°C).
    pub temp: [f32; 12],
    /// Mean rain of each month (mm).
    pub rain: [f32; 12],
}

impl Default for Climate {
    fn default() -> Self {
        // (the example of openOMSI's documentation: central Europe)
        Climate { temp: [-1.5, 0.2, 4.1, 8.9, 13.8, 17.0, 18.9, 18.4, 14.3, 9.2, 4.1, 0.4], rain: [42.0, 35.0, 41.0, 37.0, 55.0, 68.0, 71.0, 62.0, 49.0, 40.0, 47.0, 50.0] }
    }
}

impl Climate {
    fn parse(text: &str) -> Option<Climate> {
        let f = omsi_cfg::CfgFile::from_str(CLIMATE, text);
        let mut r = f.reader();
        let (mut temp, mut rain) = (None, None);
        while let Some(k) = r.next_keyword() {
            let v: Vec<f32> = r.rest_of_block().iter().filter_map(|l| l.trim().parse().ok()).collect();
            match k.as_str() {
                "temperature" => temp = <[f32; 12]>::try_from(v).ok(),
                "precipitation" => rain = <[f32; 12]>::try_from(v).ok(),
                _ => {}
            }
        }
        Some(Climate { temp: temp?, rain: rain.unwrap_or_default() })
    }

    fn text(&self) -> String {
        let block = |k: &str, v: &[f32; 12]| format!("[{k}]\r\n{}\r\n", v.iter().map(|x| format!("{x}\r\n")).collect::<String>());
        block("temperature", &self.temp) + &block("precipitation", &self.rain)
    }
}

/// A start point, as the game finds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spawn {
    pub object_id: i64,
    pub tile: [i32; 2],
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Area {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
    pub spawnpoints: Vec<Spawn>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Weather {
    pub version: u32,
    pub refresh_minutes: u64,
    pub groups: Vec<Area>,
}

impl Default for Weather {
    fn default() -> Self {
        Weather { version: 1, refresh_minutes: 15, groups: Vec::new() }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct People {
    pub tutor: String,
    pub dispatcher: String,
    pub trainee: String,
    pub rival: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answer {
    pub text: String,
    pub reply: String,
    pub money: i32,
    pub reputation: i32,
    pub trust: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Event {
    pub who: String,
    pub line: String,
    pub text: String,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Career {
    pub people: People,
    pub regulars: Vec<String>,
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Extras {
    /// (name, address and frequencies)
    pub radio: Vec<(String, String)>,
    pub climate: Option<Climate>,
    pub weather: Weather,
    pub career: Career,
}

/// The files of one map, and what they were read as.
#[derive(Debug, Default)]
pub struct Kept {
    /// The map's folder.
    pub dir: PathBuf,
    pub now: Extras,
    read: Extras,
    pub back_out: crate::back_out::Shared,
    back_out_read: BackOut,
    /// Files that are there and could not be understood: they are left alone.
    pub unread: Vec<&'static str>,
}

pub(crate) fn text_of(p: &Path) -> Option<String> {
    std::fs::read(p).ok().map(|b| omsi_cfg::decode_text(&b).trim_start_matches('\u{feff}').to_string())
}

impl Kept {
    /// `from`: where the map was read (its folder, or the installation's copy).
    pub fn load(dir: &Path, from: &Path) -> Kept {
        let mut k = Kept { dir: dir.to_path_buf(), ..Default::default() };
        if let Some(t) = text_of(&from.join(RADIO)) {
            k.now.radio = omsi_cfg::radio::station_lines(&t);
        }
        let mut unread = Vec::new();
        if let Some(t) = text_of(&from.join(CLIMATE)) {
            k.now.climate = Climate::parse(&t);
            if k.now.climate.is_none() {
                unread.push(CLIMATE);
            }
        }
        if let Some(t) = text_of(&from.join(WEATHER)) {
            match serde_json::from_str(&t) {
                Ok(w) => k.now.weather = w,
                Err(_) => unread.push(WEATHER),
            }
        }
        if let Some(t) = text_of(&from.join(CAREER)) {
            match serde_json::from_str(&t) {
                Ok(c) => k.now.career = c,
                Err(_) => unread.push(CAREER),
            }
        }
        k.unread = unread;
        k.read = k.now.clone();
        k.back_out_read = BackOut::load(from);
        k.back_out = back_out::Shared::new(k.back_out_read.clone().into());
        k
    }

    pub fn changed(&self) -> bool {
        self.now != self.read || *back_out::lock(&self.back_out) != self.back_out_read
    }

    /// Write what was changed. `starts`: the start points the map has (object, tile): the game
    /// turns the live weather off for a file that names another.
    pub fn save(&mut self, starts: &[Spawn]) -> std::io::Result<()> {
        if !self.changed() {
            return Ok(());
        }
        let (now, was) = (&self.now, &self.read);
        if now.radio != was.radio {
            let p = self.dir.join(RADIO);
            let old = text_of(&p).unwrap_or_else(|| "# The map's radio stations: name = address | frequency | frequency @ x, y\n".into());
            write_atomic(&p, omsi_cfg::radio::with_stations(&old, &now.radio).as_bytes())?;
        }
        if now.climate != was.climate {
            write_or_remove(&self.dir.join(CLIMATE), now.climate.as_ref().map(|c| c.text().into_bytes()))?;
        }
        if now.weather != was.weather {
            let mut w = now.weather.clone();
            for g in &mut w.groups {
                g.spawnpoints.retain(|s| starts.iter().any(|t| t.object_id == s.object_id && t.tile == s.tile));
            }
            w.groups.retain(|g| !g.spawnpoints.is_empty());
            w.refresh_minutes = w.refresh_minutes.clamp(15, 1440);
            for (i, g) in w.groups.iter_mut().enumerate() {
                if g.name.trim().is_empty() {
                    g.name = format!("Area {}", i + 1);
                }
            }
            write_or_remove(&self.dir.join(WEATHER), if w.groups.is_empty() { None } else { Some(serde_json::to_vec_pretty(&w)?) })?;
        }
        if now.career != was.career {
            write_or_remove(&self.dir.join(CAREER), if now.career == Career::default() { None } else { Some(serde_json::to_vec_pretty(&now.career)?) })?;
        }
        let back_out = back_out::lock(&self.back_out).clone();
        if back_out != self.back_out_read {
            back_out.save(&self.dir)?;
            self.back_out_read = back_out;
        }
        self.read = self.now.clone();
        Ok(())
    }
}

fn write_or_remove(p: &Path, data: Option<Vec<u8>>) -> std::io::Result<()> {
    match data {
        Some(d) => write_atomic(p, &d),
        None if p.exists() => std::fs::remove_file(p),
        None => Ok(()),
    }
}

/// The map's start points by object and tile.
pub fn starts(doc: &crate::doc::Document) -> Vec<Spawn> {
    let mut v = Vec::new();
    for e in &doc.global.entry_points {
        let k = doc.tiles.iter().find(|(_, t)| t.tile.objects.iter().any(|o| o.id == e.object_id)).map(|(k, _)| *k);
        if let Some(k) = k {
            v.push(Spawn { object_id: e.object_id, tile: [k.0, k.1], name: e.name.clone() });
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_maps_own_files_come_back_as_they_were_written() {
        let dir = std::env::temp_dir().join(format!("tramo-extras-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(RADIO), "# mine\nvolume = 0.4\nOld = http://example.org/a.mp3\n").unwrap();
        let start = |id, x| Spawn { object_id: id, tile: [x, 0], name: format!("S{id}") };
        let mut k = Kept::load(&dir, &dir);
        assert_eq!(k.now.radio, [("Old".to_string(), "http://example.org/a.mp3".to_string())]);
        assert!(!k.changed());
        k.now.radio.push(("New".into(), "https://example.org/b.mp3 | 94.6 @ 10, 20".into()));
        k.now.climate = Some(Climate::default());
        k.now.weather.groups = vec![
            Area { name: "Town".into(), latitude: 50.1, longitude: 14.4, spawnpoints: vec![start(7, 0), start(9, 1)] },
            Area { name: "Nobody".into(), latitude: 1.0, longitude: 1.0, spawnpoints: vec![] },
        ];
        k.now.career.events.push(Event { who: "Olga".into(), text: "Rolls!".into(), answers: vec![Answer { text: "Yes".into(), money: -5, ..Default::default() }], ..Default::default() });
        // (start point 9 was taken off the map since)
        k.save(&[start(7, 0)]).unwrap();
        let radio = std::fs::read_to_string(dir.join(RADIO)).unwrap();
        assert!(radio.starts_with("# mine\nvolume = 0.4\n") && radio.contains("New = https://example.org/b.mp3 | 94.6 @ 10, 20"), "{radio}");
        let b = Kept::load(&dir, &dir);
        assert_eq!((&b.now.radio, &b.now.climate, &b.now.career), (&k.now.radio, &k.now.climate, &k.now.career));
        assert_eq!(b.now.weather.groups.len(), 1);
        assert_eq!(b.now.weather.groups[0].spawnpoints, [start(7, 0)]);
        // emptied: the files go, the player's comments in radio.cfg stay
        let mut b = b;
        b.now = Extras::default();
        b.save(&[]).unwrap();
        assert!(!dir.join(CLIMATE).exists() && !dir.join(WEATHER).exists() && !dir.join(CAREER).exists());
        assert!(std::fs::read_to_string(dir.join(RADIO)).unwrap().starts_with("# mine"));
        // one that cannot be read is told and left alone
        std::fs::write(dir.join(CAREER), "{ broken").unwrap();
        let mut b = Kept::load(&dir, &dir);
        assert_eq!(b.unread, [CAREER]);
        b.now.climate = Some(Climate::default());
        b.save(&[]).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(CAREER)).unwrap(), "{ broken");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
