//! How much of the map is kept in graphics memory: one tile, those round the camera or all of
//! them. Only what is drawn: the map itself is always read, edited and saved whole.

use super::*;

/// A map of no more tiles than this is light whole: nothing is asked.
const SMALL: usize = 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileMode {
    /// The tile looked at.
    One,
    /// The `stream_tiles` tiles round the camera.
    Region,
    All,
}

impl TileMode {
    pub const ALL: [TileMode; 3] = [TileMode::One, TileMode::Region, TileMode::All];

    pub fn of(p: &Prefs) -> TileMode {
        match (p.tile_streaming, p.one_tile) {
            (Some(true), true) => TileMode::One,
            (Some(true), false) => TileMode::Region,
            _ => TileMode::All,
        }
    }

    pub fn keep(self, p: &mut Prefs) {
        p.tile_streaming = Some(self != TileMode::All);
        p.one_tile = self == TileMode::One;
    }

    pub fn label(self) -> &'static str {
        match self {
            TileMode::One => tr("One live tile"),
            TileMode::Region => tr("The region around"),
            TileMode::All => tr("The whole map"),
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            TileMode::One => tr("Only the tile you look at is shown: the lightest"),
            TileMode::Region => tr("The tiles round the camera are shown, and more load as you go there"),
            TileMode::All => tr("Every tile is shown at once: takes the most graphics memory"),
        }
    }
}

/// Whether the question is due for a map just opened.
pub fn due(p: &Prefs, tiles: usize) -> bool {
    tiles > SMALL && !p.tiles_ask_off
}

/// Asked when a map opens (the one tile of `TileMode::One` is all that loads meanwhile).
pub fn ask(ctx: &egui::Context, st: &mut UiState, prefs: &Prefs, tiles: usize, actions: &mut Vec<Action>) {
    let Some(again) = &mut st.ask_tiles else { return };
    let mut picked = None;
    egui::Modal::new(Id::new("ask-tiles")).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.heading(tr("How much of the map to show?"));
        ui.label(RichText::new(format!("{tiles} {}", tr("tiles"))).color(pal().text_dim));
        let before = prefs.tile_streaming.map(|_| TileMode::of(prefs));
        for m in TileMode::ALL {
            ui.add_space(6.0);
            let size = Vec2::new(ui.available_width(), 30.0);
            if ui.add_sized(size, egui::Button::new(m.label()).selected(before == Some(m))).clicked() {
                picked = Some(m);
            }
            ui.label(RichText::new(m.hint()).small().color(pal().text_dim));
        }
        ui.add_space(8.0);
        theme::tick(ui, again, tr("Ask every time a big map is opened"));
        ui.label(RichText::new(tr("The map is always saved whole, whichever you choose. Change it any time in View or in Settings.")).small().color(pal().text_dim));
    });
    if let Some(m) = picked {
        actions.push(Action::AskTiles(*again));
        actions.push(Action::SetTileMode(m));
        st.ask_tiles = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_kept_and_asked_for_big_maps() {
        let mut p: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(TileMode::of(&p), TileMode::All);
        p.stream_tiles = 49;
        for m in TileMode::ALL {
            m.keep(&mut p);
            let back: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
            assert_eq!(TileMode::of(&back), m);
            // (the size of the region outlives the other modes)
            assert_eq!(back.stream_tiles, 49);
        }
        assert!(due(&p, 930) && !due(&p, 9));
        p.tiles_ask_off = true;
        assert!(!due(&p, 930));
    }
}
