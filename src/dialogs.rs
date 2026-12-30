//! The system's file dialogs. A phone's cannot be waited for (the system takes the window away
//! while its picker is open), so there a file comes from a folder and goes to one.

#[cfg(not(target_os = "android"))]
pub use rfd::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

#[cfg(target_os = "android")]
pub use phone::{FileDialog, MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};

/// The newest entry of `folder` that ends in one of `ext` (any where there are none).
#[cfg(any(target_os = "android", test))]
fn newest(folder: &std::path::Path, ext: &[String], folders: bool) -> Option<std::path::PathBuf> {
    let fits = |p: &std::path::Path| {
        let own = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        p.is_dir() == folders && (folders || ext.is_empty() || ext.iter().any(|e| *e == own || e == "*"))
    };
    let all = std::fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| fits(p));
    all.max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok())
}

#[cfg(target_os = "android")]
mod phone {
    use std::path::{Path, PathBuf};

    use crate::i18n::tr;

    /// `openOMSI/Tramo/in` and `/out`, where the file manager reaches them.
    fn folder(name: &str) -> PathBuf {
        let d = crate::install::content_dir().join("Tramo").join(name);
        let _ = std::fs::create_dir_all(&d);
        d
    }

    #[derive(Default)]
    pub struct FileDialog {
        ext: Vec<String>,
        name: String,
    }

    impl FileDialog {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn add_filter(mut self, _: impl Into<String>, ext: &[impl ToString]) -> Self {
            self.ext.extend(ext.iter().map(|e| e.to_string().to_lowercase()));
            self
        }

        pub fn set_title(self, _: impl Into<String>) -> Self {
            self
        }

        pub fn set_directory(self, _: impl AsRef<Path>) -> Self {
            self
        }

        pub fn set_file_name(mut self, name: impl Into<String>) -> Self {
            self.name = name.into();
            self
        }

        fn from_folder(&self, folders: bool) -> Option<PathBuf> {
            let d = folder("in");
            let found = super::newest(&d, &self.ext, folders);
            let text = match &found {
                Some(f) => format!("{}: {}", tr("The newest file is taken", "Взят самый новый файл"), f.file_name().unwrap_or_default().to_string_lossy()),
                None => format!("{} {} ({})", tr("Put the file into this folder and try again:", "Положите файл в эту папку и повторите:"), d.display(), if folders { "…/".to_string() } else { self.ext.join(", ") }),
            };
            crate::android::say(&text);
            found
        }

        pub fn pick_file(self) -> Option<PathBuf> {
            self.from_folder(false)
        }

        pub fn pick_files(self) -> Option<Vec<PathBuf>> {
            self.from_folder(false).map(|f| vec![f])
        }

        pub fn pick_folder(self) -> Option<PathBuf> {
            self.from_folder(true)
        }

        pub fn save_file(self) -> Option<PathBuf> {
            let name = if self.name.is_empty() { format!("tramo.{}", self.ext.first().map(String::as_str).unwrap_or("txt")) } else { self.name.replace(['/', '\\', ':'], "_") };
            let f = folder("out").join(name);
            crate::android::say(&format!("{} {}", tr("Saved to", "Сохранено в"), f.display()));
            Some(f)
        }
    }

    pub enum MessageLevel {
        Info,
        Warning,
        Error,
    }

    pub enum MessageButtons {
        YesNo,
    }

    #[derive(PartialEq, Eq)]
    pub enum MessageDialogResult {
        Yes,
        No,
    }

    /// Said without waiting; a question is answered with no.
    #[derive(Default)]
    pub struct MessageDialog(String);

    impl MessageDialog {
        pub fn new() -> Self {
            Self::default()
        }

        pub fn set_level(self, _: MessageLevel) -> Self {
            self
        }

        pub fn set_title(self, _: impl Into<String>) -> Self {
            self
        }

        pub fn set_buttons(self, _: MessageButtons) -> Self {
            Self::default()
        }

        pub fn set_description(mut self, text: impl Into<String>) -> Self {
            self.0 = text.into();
            self
        }

        pub fn show(self) -> MessageDialogResult {
            crate::android::say(&self.0);
            MessageDialogResult::No
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_newest_file_of_the_kind_is_taken() {
        let d = std::env::temp_dir().join(format!("tramo-in-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let at = |name: &str, age: u64| {
            let f = std::fs::File::create(d.join(name)).unwrap();
            f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
        };
        at("old.OSM", 60);
        at("new.osm", 30);
        at("other.png", 0);
        let name = |ext: &[&str], folders| super::newest(&d, &ext.iter().map(|e| e.to_string()).collect::<Vec<_>>(), folders).map(|p| p.file_name().unwrap().to_string_lossy().to_string());
        assert_eq!(name(&["osm"], false).as_deref(), Some("new.osm"));
        assert_eq!(name(&["las"], false), None);
        assert_eq!(name(&[], false).as_deref(), Some("other.png"));
        assert_eq!(name(&[], true).as_deref(), Some("sub"));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
