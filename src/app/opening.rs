//! A map read on a thread of its own: the window keeps drawing and shows how far it is.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use super::*;

pub(super) struct Opening {
    cfg: PathBuf,
    /// What was open. The map's grid is global and the reader sets it to the new map's, so the
    /// old one is out of everybody's hands until the new one is there; it comes back when that
    /// cannot be read.
    old: Option<Document>,
    /// Tiles read, of how many.
    tiles: Arc<(AtomicUsize, AtomicUsize)>,
    done: Receiver<anyhow::Result<Document>>,
    /// Said once the map is open.
    pub(super) say: Vec<String>,
}

impl Opening {
    pub(super) fn start(roots: Roots, cfg: PathBuf, old: Option<Document>) -> Opening {
        let (tx, done) = std::sync::mpsc::channel();
        let tiles = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        let (seen, path) = (tiles.clone(), cfg.clone());
        // (a thread that cannot start, or a reader that panics, drops `tx`: told as a failure)
        let _ = std::thread::Builder::new().name("open-map".into()).spawn(move || {
            let _ = tx.send(Document::load(&roots, &path, |(n, of)| {
                seen.0.store(n, Ordering::Relaxed);
                seen.1.store(of, Ordering::Relaxed);
            }));
        });
        Opening { cfg, old, tiles, done, say: Vec::new() }
    }

    /// The map, or why there is none, once the reader is through.
    fn poll(&self) -> Option<anyhow::Result<Document>> {
        match self.done.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!("{}", tr("the program log says why")))),
        }
    }

    /// How far it is, over an empty window; nothing under it can be clicked meanwhile.
    pub(super) fn window(&self, ctx: &egui::Context) {
        let (n, of) = (self.tiles.0.load(Ordering::Relaxed), self.tiles.1.load(Ordering::Relaxed));
        egui::Modal::new(egui::Id::new("opening")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(tr("Opening the map"));
            if let Some(f) = self.cfg.parent().and_then(|d| d.file_name()) {
                ui.label(f.to_string_lossy());
            }
            ui.add_space(6.0);
            let text = if of > 0 && n >= of { tr("Lines, traffic and the rest of the map…").to_string() } else { format!("{n} {} {of} {}", tr("of"), tr("tiles")) };
            ui.add(egui::ProgressBar::new(n as f32 / of.max(1) as f32).text(text).desired_width(ui.available_width()));
        });
    }
}

impl App {
    /// The map being read, once it is there: opened.
    pub(super) fn poll_opening(&mut self) {
        let Some(read) = self.opening.as_ref().and_then(Opening::poll) else { return };
        let Some(o) = self.opening.take() else { return };
        self.ed.doc = o.old;
        match read {
            Ok(doc) => {
                self.prefs.push_recent(&o.cfg);
                self.ui.vcs.map_opened(&doc, &self.collab.name);
                self.after_open(doc);
                // TRAMO_TOOL=traffic: that tool on once the map is open (checks of its panel
                // and its view without a person at the screen)
                if let Some(t) = std::env::var("TRAMO_TOOL").ok().and_then(|t| Tool::ALL.into_iter().find(|x| format!("{x:?}").eq_ignore_ascii_case(t.trim()))) {
                    self.ed.set_tool(t);
                }
                o.say.into_iter().for_each(|t| self.ed.toast(t));
            }
            Err(e) => {
                if let Some(doc) = &self.ed.doc {
                    omsi_map::configure_grid(&doc.global);
                }
                self.ed.error(format!("{}: {e}", tr("Could not open the map")));
            }
        }
        crate::logging::busy("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(o: &Opening) -> anyhow::Result<Document> {
        loop {
            if let Some(r) = o.poll() {
                return r;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn a_map_is_read_aside_and_says_how_far_it_is() {
        let _map = crate::doc::one_map();
        let roots = crate::doc::tests::scratch("opening");
        let mut doc = crate::doc::tests::sample_map(&roots);
        crate::doc::save(&mut doc).unwrap();
        let o = Opening::start(roots.clone(), doc.dir.join("global.cfg"), None);
        assert_eq!(wait(&o).unwrap().tiles.len(), 3);
        assert_eq!((o.tiles.0.load(Ordering::Relaxed), o.tiles.1.load(Ordering::Relaxed)), (3, 3));
        let o = Opening::start(roots.clone(), doc.dir.join("none.cfg"), None);
        assert!(wait(&o).is_err());
        let _ = std::fs::remove_dir_all(&roots.content);
    }
}
