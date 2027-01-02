//! The app's side of the Build mode (`ui_construct`): its window opened, an object read into
//! it, and what was built written into the content folder and put on the map.

use super::App;
use crate::i18n::tr;
use crate::ui_construct::Ask;

impl App {
    pub(super) fn construct_action(&mut self, a: Ask) {
        let Some(roots) = self.roots.clone() else {
            self.ed.toast(tr("Choose the OMSI installation first"));
            return;
        };
        match a {
            Ask::Toggle => self.construct.open = !self.construct.open,
            Ask::Edit(rel) => {
                if !self.construct.edit(&roots, &rel) {
                    self.ed.error(format!("{rel}: {}", tr("it was not made in the Build mode")));
                }
            }
            Ask::Save { new } => {
                // (what the selected object's panel has yet to write goes first: it is kept)
                self.drop_mesh_session(false);
                match self.construct.save(&roots, new) {
                    Ok((rel, made)) => {
                        self.mesh_known = None;
                        self.forget_object(&rel);
                        self.lib.start_scan(&roots);
                        if made {
                            self.construct.open = false;
                            self.ed.set_tool(crate::editor::Tool::Objects);
                            self.ed.object_type = Some(rel);
                            self.ed.place_heading = 0.0;
                            self.ed.toast(tr("Saved as an object: click where it goes"));
                        } else {
                            self.ed.toast(tr("Saved: every copy of it on the map shows the change"));
                        }
                    }
                    Err(e) => self.ed.error(e.to_string()),
                }
            }
        }
    }
}
