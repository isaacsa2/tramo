//! `ai_back_out.cfg` beside a map: openOMSI's timetable buses back out of dead-end terminal
//! bays on a map that has it (openOMSI's `docs/AI_BACK_OUT.md`). `key = value` lines, `#`
//! starts a comment. Only the values changed here are written: every other line, those this
//! editor does not know too, stays as it is.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::doc::safe::write_atomic;

pub const FILE: &str = "ai_back_out.cfg";
pub const IGNORE_STOPS: &str = "ignore_stops";
/// What a file made here starts with: the game takes its defaults for what is not set.
const NEW: &str = "# openOMSI: timetable buses back out of dead-end bays (key = value)\n";

/// A number the game reads: its default and the range it is held to.
pub struct Field {
    pub key: &'static str,
    pub default: f32,
    pub range: (f32, f32),
}

const fn field(key: &'static str, default: f32, min: f32, max: f32) -> Field {
    Field { key, default, range: (min, max) }
}

pub static FIELDS: [Field; 6] = [
    field("speed", 1.2, 0.3, 2.0),
    field("max_distance", 60.0, 0.0, 200.0),
    field("margin", 1.0, 0.0, 20.0),
    field("look_ahead", 25.0, 0.0, 100.0),
    field("turn_degrees", 150.0, 90.0, 180.0),
    field("turn_metres", 12.0, 3.0, 40.0),
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct BackOut {
    /// The file is there: that alone turns it on.
    pub on: bool,
    /// The file's text. Turned off it waits in Tramo's own folder of the map.
    pub text: String,
}

/// A map's, shared with the undo steps that put it back.
pub type Shared = Arc<Mutex<BackOut>>;

pub fn lock(s: &Shared) -> MutexGuard<'_, BackOut> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

/// A line's key and value, as the game reads them.
fn entry(line: &str) -> Option<(&str, &str)> {
    let (k, v) = line.split('#').next()?.split_once('=')?;
    Some((k.trim(), v.trim()))
}

impl BackOut {
    pub fn load(map_dir: &Path) -> BackOut {
        match crate::extras::text_of(&map_dir.join(FILE)) {
            Some(text) => BackOut { on: true, text },
            None => BackOut { on: false, text: crate::extras::text_of(&map_dir.join(crate::own::FOLDER).join(FILE)).unwrap_or_default() },
        }
    }

    pub fn save(&self, map_dir: &Path) -> std::io::Result<()> {
        let live = map_dir.join(FILE);
        if self.on {
            return write_atomic(&live, self.text.as_bytes());
        }
        if live.exists() {
            let own = crate::geo::dir_of(map_dir);
            std::fs::create_dir_all(&own)?;
            write_atomic(&own.join(FILE), self.text.as_bytes())?;
            std::fs::remove_file(live)?;
        }
        Ok(())
    }

    pub fn turn(&mut self, on: bool) {
        self.on = on;
        if on && self.text.is_empty() {
            self.text = NEW.into();
        }
    }

    /// The value the game takes: the last line it can read, else the default.
    pub fn number(&self, f: &Field) -> f32 {
        let read = |v: &str| v.parse::<f32>().ok().filter(|v| v.is_finite() && *v >= 0.0);
        self.text.lines().filter_map(entry).filter(|(k, _)| *k == f.key).filter_map(|(_, v)| read(v)).last().map_or(f.default, |v| v.clamp(f.range.0, f.range.1))
    }

    /// The object ids of the stops no bus backs out from, as written.
    pub fn ignored_stops(&self) -> Vec<String> {
        let v = self.text.lines().filter_map(entry).filter(|(k, _)| *k == IGNORE_STOPS).last().map_or("", |(_, v)| v);
        v.split(',').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect()
    }

    /// Write `value` on the key's last line (the one the game goes by), keeping the comment
    /// after it, or on a new line.
    pub fn set(&mut self, key: &str, value: &str) {
        let mut lines: Vec<String> = self.text.split('\n').map(str::to_string).collect();
        if let Some(line) = lines.iter_mut().rev().find(|l| entry(l).is_some_and(|(k, _)| k == key)) {
            let from = line.find('=').map_or(line.len(), |i| i + 1);
            let to = from + line[from..].split('#').next().unwrap_or("").trim_end().len();
            *line = format!("{} {value}{}", &line[..from], &line[to..]);
            self.text = lines.join("\n");
            return;
        }
        let end = if self.text.contains("\r\n") { "\r\n" } else { "\n" };
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push_str(end);
        }
        self.text.push_str(&format!("{key} = {value}{end}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field_of(key: &str) -> &'static Field {
        FIELDS.iter().find(|f| f.key == key).unwrap()
    }

    #[test]
    fn what_is_not_known_stays_when_a_value_changes() {
        let mut b = BackOut { on: true, text: "# mine\r\nspeed = 0.5\r\nspeed = 1.5   # m/s\r\n  new_key = 7\r\nno sense\r\nignore_stops =       # ids".into() };
        assert_eq!(b.number(field_of("speed")), 1.5);
        assert!(b.ignored_stops().is_empty());
        b.set("speed", "0.8");
        b.set(IGNORE_STOPS, "12, 34");
        b.set("margin", "2");
        assert_eq!(b.text, "# mine\r\nspeed = 0.5\r\nspeed = 0.8   # m/s\r\n  new_key = 7\r\nno sense\r\nignore_stops = 12, 34       # ids\r\nmargin = 2\r\n");
        assert_eq!((b.number(field_of("speed")), b.number(field_of("margin"))), (0.8, 2.0));
        assert_eq!(b.ignored_stops(), ["12", "34"]);
    }

    #[test]
    fn numbers_are_read_as_the_game_reads_them() {
        let b = BackOut { on: true, text: "speed = 9\n#margin = 5\nlook_ahead = 30\nlook_ahead = far\nturn_degrees = -1\n".into() };
        let got: Vec<f32> = ["speed", "margin", "look_ahead", "turn_degrees", "max_distance"].iter().map(|k| b.number(field_of(k))).collect();
        assert_eq!(got, [2.0, 1.0, 30.0, 150.0, 60.0]);
    }

    #[test]
    fn turned_off_and_on_again_nothing_is_lost() {
        let dir = std::env::temp_dir().join(format!("tramo-back-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(BackOut::load(&dir), BackOut::default());
        let text = "new_key = 7\nspeed = 0.8\n";
        std::fs::write(dir.join(FILE), text).unwrap();
        let mut b = BackOut::load(&dir);
        assert!(b.on);
        b.turn(false);
        b.save(&dir).unwrap();
        assert!(!dir.join(FILE).exists());
        let mut b = BackOut::load(&dir);
        assert!(!b.on);
        b.turn(true);
        b.save(&dir).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), text);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
