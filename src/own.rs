//! The folders and names of what Tramo writes, and those of the editor it is made from: maps,
//! objects and data written under the old name stay usable where they are.

use std::path::{Path, PathBuf};

/// Tramo's folder below `Sceneryobjects`, `Splines`, the content folder and a map's folder.
pub const FOLDER: &str = "Tramo";
/// What that folder was called before 0.6.
pub const OLD: &str = "openMapper";
/// The old name in lower case, as files and comment lines had it.
const OLD_LOW: &str = "openmapper";

/// Tramo's data folder in `parent` (the content folder, or a map's). One of the old name
/// becomes it the first time, so that history, backups and a map's groups go on; where it
/// can't be renamed it is used as it is.
pub fn dir(parent: &Path) -> PathBuf {
    let new = parent.join(FOLDER);
    take_over(&new, &parent.join(OLD))
}

/// `new`, made of `old` when only that is there; `old` itself when it can't be renamed.
pub fn take_over(new: &Path, old: &Path) -> PathBuf {
    if new.exists() || !old.exists() {
        return new.to_path_buf();
    }
    match std::fs::rename(old, new) {
        Ok(()) => {
            log::info!("{} is {} now", old.display(), new.display());
            new.to_path_buf()
        }
        // (another Tramo was quicker)
        Err(_) if new.exists() => new.to_path_buf(),
        Err(e) => {
            log::warn!("{} is used as it is: {e}", old.display());
            old.to_path_buf()
        }
    }
}

/// A file or folder written in the game's folder by the editor (`rel` from the content folder,
/// any case and slashes): what is below its own folder there, in lower case.
pub fn made(rel: &str) -> Option<String> {
    let low = rel.replace('/', "\\").to_lowercase();
    let below = low.strip_prefix("sceneryobjects\\").or_else(|| low.strip_prefix("splines\\"))?;
    [FOLDER.to_lowercase().as_str(), OLD_LOW].iter().find_map(|f| below.strip_prefix(f)?.strip_prefix('\\')).map(str::to_string)
}

pub fn is_made(rel: &str) -> bool {
    made(rel).is_some()
}

/// A name of a file or a line with the old name in it, as it would be written now.
pub fn renamed(text: &str) -> String {
    text.replace(OLD, FOLDER).replace(OLD_LOW, "tramo")
}

/// The same name as it was written before.
pub fn before(text: &str) -> String {
    text.replace(FOLDER, OLD).replace("tramo", OLD_LOW)
}

/// `text` says `mark` (a mark of this editor's), under either name.
pub fn says(text: &str, mark: &str) -> bool {
    text.contains(mark) || text.contains(&before(mark))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_made_under_either_name_is_known() {
        assert_eq!(made("Sceneryobjects\\Tramo\\Town\\junction_1.sco").as_deref(), Some("town\\junction_1.sco"));
        assert_eq!(made("splines/openMapper/Avenue.sli").as_deref(), Some("avenue.sli"));
        assert!(!is_made("Sceneryobjects\\Tramontana\\a.sco") && !is_made("Vehicles\\Tramo\\a.bus"));
        assert!(says("x\nCreated with openMapper 0.4\n", "Created with Tramo") && says("Created with Tramo 1", "Created with Tramo"));
        assert!(!says("Created by hand", "Created with Tramo"));
    }

    #[test]
    fn an_old_data_folder_goes_on_under_the_new_name() {
        let t = std::env::temp_dir().join(format!("tramo-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&t);
        std::fs::create_dir_all(t.join(OLD).join("history")).unwrap();
        assert_eq!(dir(&t), t.join(FOLDER));
        assert!(t.join(FOLDER).join("history").is_dir() && !t.join(OLD).exists());
        // (one written again under the old name is left alone)
        std::fs::create_dir_all(t.join(OLD)).unwrap();
        assert_eq!(dir(&t), t.join(FOLDER));
        assert!(t.join(OLD).is_dir());
        let _ = std::fs::remove_dir_all(&t);
    }
}
