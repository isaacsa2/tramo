//! What the menu offers for what was clicked: the entries, each with its icon, words, key and
//! hint, and why one is greyed out. No drawing here, so the tests can ask what is offered.

use glam::DVec3;

use crate::controls::{key_text, Cmd};
use crate::doc::{tile_of, Sel, TileKey};
use crate::editor::Editor;
use crate::i18n::{tr, trc};
use crate::icons::Icon;
use crate::library::{Category, Library};

/// What the right click was on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// One object: free, hanging on another, or a row along a road.
    Object(Sel),
    Spline(TileKey, i64),
    /// Several things selected (a group, a box), the click on one of them.
    Many(usize),
    /// The ground of a tile, nothing on it under the cursor.
    Ground(DVec3, TileKey),
    /// Where the map has no tile yet.
    Beyond(DVec3),
    /// The sky.
    Nothing,
}

impl Target {
    /// From what was under the cursor (`hit`) when the menu opened, the ground point clicked
    /// and the selection (a right click selects what it is on, its group with it).
    pub fn of(ed: &Editor, hit: Option<Sel>, ground: Option<DVec3>) -> Target {
        let sels = ed.selection();
        let thing = |s: Sel| match s {
            Sel::Spline(k, id) => Target::Spline(k, id),
            s => Target::Object(s),
        };
        match hit {
            Some(h) if sels.len() > 1 && sels.contains(&h) => Target::Many(sels.len()),
            Some(h) => thing(h),
            None => match ground {
                Some(g) => {
                    let k = tile_of(g.truncate());
                    if ed.doc.as_ref().map(|d| d.tiles.contains_key(&k)).unwrap_or(false) {
                        Target::Ground(g, k)
                    } else {
                        Target::Beyond(g)
                    }
                }
                None if sels.len() > 1 => Target::Many(sels.len()),
                None => sels.first().map(|s| thing(*s)).unwrap_or(Target::Nothing),
            },
        }
    }

    /// The selection's own menu, when the click was elsewhere (the ground) and something is
    /// selected: offered as a submenu there.
    pub fn of_selection(ed: &Editor) -> Option<Target> {
        let sels = ed.selection();
        match sels.len() {
            0 => None,
            1 => Some(match sels[0] {
                Sel::Spline(k, id) => Target::Spline(k, id),
                s => Target::Object(s),
            }),
            n => Some(Target::Many(n)),
        }
    }
}

/// How far round the point the ground is levelled (m): the "Level the ground here" sizes.
pub const LEVEL_SIZES: [u16; 4] = [5, 10, 20, 40];
/// Heights the camera's eye goes to above the point (m).
pub const EYE_HEIGHTS: [u16; 4] = [2, 20, 100, 500];

/// How a point's coordinates are copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coords {
    /// East, north, height in the map's own metres.
    Map,
    /// The tile and the place on it, as OMSI's tile files have it.
    Tile,
}

/// One thing the menu can do.
#[derive(Debug, Clone, PartialEq)]
pub enum Do {
    // the clipboard and the selection
    Copy,
    Cut,
    Paste,
    Duplicate,
    Delete,
    SelectAll,
    Deselect,
    GoTo,
    Group,
    Ungroup,
    Hide,
    /// Everything but the selection hidden (Hammer's Shift+H).
    HideOthers,
    Lock,
    ShowHidden,
    UnlockAll,
    /// Paste special: copies with an offset (its window).
    PasteSpecial,
    /// Random turns, tilts, sizes and places (its window).
    Randomize,
    /// The view cut down to a box round the selection.
    CordonToSelection,
    /// The whole map in sight again.
    CordonOff,
    AlikeTile,
    AlikeMap,
    // one object
    Replace(String),
    LeanGround,
    LeanSurface,
    Upright,
    AlongRoad,
    ResetRotation,
    ResetScale,
    OntoRoad,
    OffRoad,
    LevelUnder,
    /// The Terrain tool's Objects to ground, on the selection.
    ToGround,
    CrossingEditor,
    Reveal(String),
    /// The Textures and looks window for an object's type.
    Looks(String),
    /// A made building out as OBJ, or (true) its UV layout to paint on.
    ExportBuilding(String, bool),
    // a road
    WholeRoad,
    Reverse,
    SplitHere,
    JoinNext,
    JoinPrev,
    Retype(String),
    Straighten,
    EvenSlope,
    LayOnGround,
    CloseGaps,
    CompleteTo,
    PolygonFromSplines,
    /// The selected splines' lanes as one object of AI paths (an AI cube).
    AiPathsObject,
    JunctionHere,
    BayHere,
    SplineEditor(String),
    CopyProfile(String),
    // several
    LineUp,
    SpaceEvenly,
    SameEast,
    SameNorth,
    SameHeading,
    RandomHeadings,
    SavePreset,
    ExportModel,
    // the ground
    PlaceHere(String),
    Level(u16),
    Measure,
    Pivot,
    EyeHeight(u16),
    CopyCoords(Coords),
    DrawPolygon,
    AddTile,
    TilePick(TileKey),
    TileExport(TileKey),
    TileRemove(TileKey),
    TileRevert(TileKey),
}

impl Do {
    pub fn icon(&self) -> Icon {
        match self {
            Do::Copy | Do::CopyCoords(_) | Do::CopyProfile(_) => Icon::Copy,
            Do::Cut | Do::SplitHere => Icon::Cut,
            Do::Paste => Icon::Paste,
            Do::Duplicate => Icon::Duplicate,
            Do::Delete | Do::TileRemove(_) => Icon::Delete,
            Do::SelectAll | Do::AlikeTile | Do::AlikeMap | Do::WholeRoad | Do::SameHeading => Icon::SelectAll,
            Do::Deselect => Icon::Deselect,
            Do::GoTo => Icon::Focus,
            Do::Group => Icon::Group,
            Do::Ungroup => Icon::Ungroup,
            Do::Hide | Do::HideOthers => Icon::Hidden,
            Do::PasteSpecial => Icon::Duplicate,
            Do::Randomize => Icon::Shuffle,
            Do::CordonToSelection | Do::CordonOff => Icon::Fit,
            Do::ShowHidden => Icon::Visible,
            Do::Lock => Icon::Lock,
            Do::UnlockAll => Icon::Unlock,
            Do::Replace(_) | Do::Retype(_) => Icon::Swap,
            Do::LeanGround => Icon::Terrain,
            Do::LeanSurface => Icon::Layers,
            Do::Upright | Do::ResetRotation => Icon::Restart,
            Do::AlongRoad | Do::OntoRoad => Icon::Road,
            Do::OffRoad => Icon::LinkOff,
            Do::ResetScale => Icon::Scale,
            Do::LevelUnder | Do::Level(_) => Icon::Flatten,
            Do::ToGround => Icon::Ground,
            Do::CrossingEditor => Icon::Crossing,
            Do::Reveal(_) => Icon::Folder,
            Do::Looks(_) => Icon::Texture,
            Do::ExportBuilding(_, _) => Icon::UploadFile,
            Do::Reverse => Icon::Reverse,
            Do::JoinNext | Do::JoinPrev => Icon::Link,
            Do::Straighten => Icon::Straighten,
            Do::EvenSlope => Icon::Slope,
            Do::LayOnGround => Icon::Ground,
            Do::CloseGaps => Icon::Terrain,
            Do::CompleteTo => Icon::Complete,
            Do::PolygonFromSplines => Icon::Line,
            Do::AiPathsObject => Icon::Route,
            Do::JunctionHere => Icon::Junction,
            Do::BayHere => Icon::Bus,
            Do::SplineEditor(_) => Icon::Profile,
            Do::LineUp => Icon::LineUp,
            Do::SpaceEvenly => Icon::Spread,
            Do::SameEast => Icon::SwapVert,
            Do::SameNorth => Icon::Swap,
            Do::RandomHeadings => Icon::Shuffle,
            Do::SavePreset => Icon::Inventory,
            Do::ExportModel | Do::TileExport(_) => Icon::UploadFile,
            Do::PlaceHere(_) => Icon::Objects,
            Do::Measure => Icon::Line,
            Do::Pivot => Icon::Rotate,
            Do::EyeHeight(_) => Icon::Camera,
            Do::DrawPolygon => Icon::Polygon,
            Do::AddTile => Icon::Add,
            Do::TilePick(_) => Icon::Tiles,
            Do::TileRevert(_) => Icon::History,
        }
    }

    /// Its words in the menu (an asset by its name in the library).
    pub fn label(&self, lib: &Library) -> String {
        let name = |rel: &str| lib.find(rel).map(|a| a.name.clone()).unwrap_or_else(|| rel.rsplit('\\').next().unwrap_or(rel).to_string());
        match self {
            Do::Copy => tr("Copy").into(),
            Do::Cut => tr("Cut").into(),
            Do::Paste => tr("Paste here").into(),
            Do::Duplicate => tr("Duplicate").into(),
            Do::Delete => tr("Delete").into(),
            Do::SelectAll => tr("Select all").into(),
            Do::Deselect => tr("Deselect").into(),
            Do::GoTo => tr("Go to").into(),
            Do::Group => trc("verb", "Group").into(),
            Do::Ungroup => tr("Ungroup").into(),
            Do::Hide => tr("Hide").into(),
            Do::HideOthers => tr("Hide everything else").into(),
            Do::PasteSpecial => tr("Paste special…").into(),
            Do::Randomize => tr("Randomize…").into(),
            Do::CordonToSelection => tr("Cordon to the selection").into(),
            Do::CordonOff => tr("Cordon off: the whole map").into(),
            Do::Lock => tr("Lock").into(),
            Do::ShowHidden => tr("Show what is hidden").into(),
            Do::UnlockAll => tr("Unlock all").into(),
            Do::AlikeTile => tr("Same type on this tile").into(),
            Do::AlikeMap => tr("Same type on the map").into(),
            Do::Replace(rel) | Do::Retype(rel) | Do::PlaceHere(rel) => crate::ui::short(&name(rel), 40),
            Do::LeanGround => tr("Lean with the ground").into(),
            Do::LeanSurface => tr("Lean with the surface").into(),
            Do::Upright => tr("Stand upright").into(),
            Do::AlongRoad => tr("Along the nearest road").into(),
            Do::ResetRotation => tr("Reset rotation").into(),
            Do::ResetScale => tr("Reset scale").into(),
            Do::OntoRoad => tr("Put on the nearest road").into(),
            Do::OffRoad => tr("Detach from the spline").into(),
            Do::LevelUnder => tr("Level the ground under it").into(),
            Do::ToGround => tr("Turn into ground…").into(),
            Do::CrossingEditor => tr("Paths through this junction…").into(),
            Do::Reveal(_) => tr("Open its folder").into(),
            Do::Looks(_) => tr("Textures and looks…").into(),
            Do::ExportBuilding(_, false) => tr("Export the building (OBJ)…").into(),
            Do::ExportBuilding(_, true) => tr("UV layout to paint…").into(),
            Do::WholeRoad => tr("The whole road").into(),
            Do::Reverse => tr("Reverse direction").into(),
            Do::SplitHere => tr("Cut the road here").into(),
            Do::JoinNext => tr("Join with the next piece").into(),
            Do::JoinPrev => tr("Join with the piece before").into(),
            Do::Straighten => tr("Straighten").into(),
            Do::EvenSlope => tr("Even slope end to end").into(),
            Do::LayOnGround => tr("Lay on the ground").into(),
            Do::CloseGaps => tr("Close gaps").into(),
            Do::CompleteTo => tr("Complete to").into(),
            Do::PolygonFromSplines => tr("From the selected splines").into(),
            Do::AiPathsObject => tr("AI paths object from the splines").into(),
            Do::JunctionHere => tr("Make a junction here").into(),
            Do::BayHere => tr("Bus bay here").into(),
            Do::SplineEditor(_) => tr("Spline editor…").into(),
            Do::CopyProfile(_) => tr("Copy its profile").into(),
            Do::LineUp => tr("Line up").into(),
            Do::SpaceEvenly => tr("Space evenly").into(),
            Do::SameEast => tr("Same east").into(),
            Do::SameNorth => tr("Same north").into(),
            Do::SameHeading => tr("All like this one").into(),
            Do::RandomHeadings => tr("Random headings").into(),
            Do::SavePreset => tr("Save as preset…").into(),
            Do::ExportModel => tr("Export…").into(),
            Do::Level(r) => format!("{r} m"),
            Do::Measure => tr("Measure from here").into(),
            Do::Pivot => tr("Turn round this point").into(),
            Do::EyeHeight(h) => format!("{h} m"),
            Do::CopyCoords(Coords::Map) => tr("East, north, height").into(),
            Do::CopyCoords(Coords::Tile) => tr("Tile and place on it").into(),
            Do::DrawPolygon => tr("Draw a polygon").into(),
            Do::AddTile => tr("Add a tile here").into(),
            Do::TilePick(_) => tr("Tile properties").into(),
            Do::TileExport(_) => tr("Export as OBJ or .x…").into(),
            Do::TileRemove(_) => tr("Remove the tile").into(),
            Do::TileRevert(_) => tr("Back as last saved").into(),
        }
    }

    /// The key that does the same, as the user has it ("" : none).
    pub fn keys(&self) -> String {
        let cmd = match self {
            Do::Copy => Cmd::Copy,
            Do::Cut => Cmd::Cut,
            Do::Paste => Cmd::Paste,
            Do::Duplicate => Cmd::Duplicate,
            Do::Delete => Cmd::Delete,
            Do::SelectAll => Cmd::SelectAll,
            Do::GoTo => Cmd::Focus,
            Do::Group => Cmd::Group,
            Do::Ungroup => Cmd::Ungroup,
            Do::Hide => Cmd::HideSelected,
            Do::HideOthers => Cmd::HideUnselected,
            Do::ShowHidden => Cmd::UnhideAll,
            Do::PasteSpecial => Cmd::PasteSpecial,
            Do::CompleteTo => Cmd::CompleteTo,
            Do::PolygonFromSplines => Cmd::Polygon,
            Do::DrawPolygon => Cmd::PolygonClick,
            Do::Measure => Cmd::Ruler,
            Do::Deselect => return "Esc".into(),
            Do::WholeRoad => return tr("Double-click").into(),
            _ => return String::new(),
        };
        key_text(cmd)
    }

    /// What it does, in a line (its hover text).
    pub fn help(&self) -> &'static str {
        match self {
            Do::Copy => tr("The selection to the clipboard"),
            Do::Cut => tr("The selection to the clipboard, taken off the map"),
            Do::Paste => tr("What was copied, put where the click was"),
            Do::Duplicate => tr("A copy of the selection beside it"),
            Do::Delete => tr("The selection taken off the map (Undo brings it back)"),
            Do::SelectAll => tr("Everything on the map"),
            Do::Deselect => tr("Nothing selected"),
            Do::GoTo => tr("The view moves to the selection"),
            Do::Group => tr("Keep these together: a click on one selects all of them"),
            Do::Ungroup => tr("They are single things again"),
            Do::Hide => tr("Left out of the view and of clicks until shown again or the map is closed; the map files are not changed"),
            Do::Lock => tr("Clicks and boxes in the view pass it by, so it cannot be moved by mistake; until unlocked or the map is closed"),
            Do::HideOthers => tr("Only the selection stays in sight, as Hammer's isolate; the map files are not changed"),
            Do::ShowHidden => tr("Everything hidden is drawn again (and selected, when it is a handful)"),
            Do::PasteSpecial => tr("Copies of the selection with an offset, a turn and a size step, or along a road; one undo step"),
            Do::Randomize => tr("Each selected object turned, tilted, grown and moved by its own random amount"),
            Do::CordonToSelection => tr("Outside a box round the selection nothing is drawn or picked; only the view, the map is saved whole"),
            Do::CordonOff => tr("The cordon box goes: everything is drawn again"),
            Do::UnlockAll => tr("Everything locked from this menu can be clicked again and is selected"),
            Do::AlikeTile => tr("Every one of this type on the tile it stands on"),
            Do::AlikeMap => tr("Select every one of this type on the map"),
            Do::Replace(_) => tr("This object takes this one's place, where it stands, turned so"),
            Do::Retype(_) => tr("The selected roads become this type"),
            Do::LeanGround => crate::ui_edit::lean_help(),
            Do::LeanSurface => crate::ui_edit::lean_surface_help(),
            Do::Upright => tr("Stand it upright again"),
            Do::AlongRoad => tr("Turn it the way the nearest road runs beside it"),
            Do::ResetRotation => tr("Facing north and standing upright, as it was made"),
            Do::ResetScale => tr("Back to the object it was a scaled copy of"),
            Do::OntoRoad => tr("It becomes part of the nearest road's objects and follows the road from then on"),
            Do::OffRoad => tr("It becomes a free object where it stands. A row of several copies becomes one object; an object at an absolute height keeps the height above the ground there."),
            Do::LevelUnder => tr("The ground under it made level with its foot, blending in 3 m round it (a house on a slope)"),
            Do::ToGround => tr("The Terrain tool's Objects to ground, on what is selected: the ground takes the shape of its top and is painted under it"),
            Do::CrossingEditor => tr("The paths of a crossing or junction object, its blocking and its traffic light program, edited on the map"),
            Do::Reveal(_) => tr("Its file shown in the file manager"),
            Do::Looks(_) => tr("Its looks (texture variants) side by side; one click puts one on, or change a picture of it"),
            Do::ExportBuilding(_, false) => tr("The made building as a Wavefront OBJ with its textures (PNG)"),
            Do::ExportBuilding(_, true) => tr("This building becomes a copy of its own with one texture; its UV layout (2048 px PNG) and that texture are written to paint on"),
            Do::WholeRoad => tr("Every piece linked on from this one (or double-click the road)"),
            Do::Reverse => crate::ui_edit::reverse_help(),
            Do::SplitHere => tr("Two pieces where the click was, still joined"),
            Do::JoinNext => tr("One piece again with the one after it, where the two make one curve"),
            Do::JoinPrev => tr("One piece again with the one before it, where the two make one curve"),
            Do::Straighten => tr("A straight line between its two ends; a road joined to it keeps its own shape"),
            Do::EvenSlope => tr("Both gradients to the straight climb between the ends' heights"),
            Do::LayOnGround => crate::ui_edit::lay_help(),
            Do::CloseGaps => crate::ui_edit::gaps_help(),
            Do::CompleteTo => crate::complete::help(),
            Do::PolygonFromSplines => tr("A flat polygon object inside the selected splines (a square, a car park)"),
            Do::AiPathsObject => tr("The lanes of the selected splines (invisible AI splines or whole roads) become the [path]s of one object of their own, an AI cube, saved as a standalone .sco and opened in the crossing editor"),
            Do::JunctionHere => tr("Where roads meet or cross within 25 m of the click, a junction is made, as Auto-Junction makes them"),
            Do::BayHere => tr("A bus bay on the side of the road that was clicked, with the bay settings of the Roads tool"),
            Do::SplineEditor(_) => tr("Edit this spline's .sli: its cross-section, textures and paths"),
            Do::CopyProfile(_) => tr("Remember its road type: Road type then offers it for other roads, and the Roads tool draws with it"),
            Do::LineUp => tr("On the straight line between the two farthest apart, at equal steps (posts, lamps, a row of trees)"),
            Do::SpaceEvenly => tr("Equal steps between the two farthest apart, each keeping its distance to the side"),
            Do::SameEast => tr("Each moved east or west to the east of the one in the properties (a column)"),
            Do::SameNorth => tr("Each moved north or south to the north of the one in the properties (a row)"),
            Do::SameHeading => tr("Every selected object takes the heading of the one in the properties"),
            Do::RandomHeadings => tr("Every selected object turned its own random way (trees, bushes, rocks)"),
            Do::SavePreset => tr("The selection kept to be placed again, here and in other maps"),
            Do::ExportModel => tr("The selection written as a 3D model (OBJ, glTF, FBX and more)"),
            Do::PlaceHere(_) => tr("This object put where the click was"),
            Do::Level(_) => tr("The ground round the click made level at its height there, blending back 6 m further out"),
            Do::Measure => tr("The ruler starts here: the next click ends it"),
            Do::Pivot => tr("The camera turns round this point from now on, the eye staying where it is"),
            Do::EyeHeight(_) => tr("The camera looks at this point from this height above it"),
            Do::CopyCoords(_) => tr("The coordinates of the point clicked, to the clipboard"),
            Do::DrawPolygon => tr("Click the corners of a flat polygon object on the map"),
            Do::AddTile => tr("An empty tile where the click was, next to the map"),
            Do::TilePick(_) => tr("The Tiles tool with this tile picked: its water, lamps and imagery on the right"),
            Do::TileExport(_) => tr("The tile's ground, roads and objects written as an OBJ or DirectX .x model"),
            Do::TileRemove(_) => tr("The tile and everything on it taken off the map (Undo brings it back)"),
            Do::TileRevert(_) => tr("This tile alone read again from the saved map: its changes since go, the other tiles keep theirs (Undo brings them back)"),
        }
    }
}

/// A panel of its own inside a submenu (numbers to type, a list to search).
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    /// A road's heights, gradients, cant and headings at its ends.
    Ends(TileKey, i64),
    /// The rows of objects along a road, and a new one.
    Rows,
    /// Objects to put in this one's place, searched.
    Replace(Category),
    /// Road types for the selected roads, searched.
    Retype,
    /// The camera's eye any height above the point.
    EyeHeight,
    /// What it is: type, file, place, size.
    Facts,
}

/// One line of the menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// An entry; greyed out with the reason given.
    Do(Do, Option<&'static str>),
    /// A submenu: its words, icon, hover text and entries.
    Sub(&'static str, Icon, &'static str, Vec<Item>),
    Panel(Panel),
    Sep,
}

/// What the entries depend on, read from the editor once when the menu is drawn.
#[derive(Debug, Clone)]
pub struct Facts {
    pub selected: usize,
    pub objects: usize,
    pub splines: usize,
    pub clip: bool,
    pub in_group: bool,
    pub grouped: bool,
    pub hidden: usize,
    pub locked: usize,
    /// The view is cut down to a cordon box.
    pub cordon: bool,
    pub tiles: usize,
    /// The file of the one thing clicked, and its category.
    pub file: Option<String>,
    pub category: Option<Category>,
    pub tree: bool,
    pub hanging: bool,
    pub tilted: bool,
    pub turned: bool,
    pub scaled: bool,
    pub next: bool,
    pub prev: bool,
    pub straight: bool,
    pub rows: bool,
    /// A road under the point clicked.
    pub road_here: bool,
    /// The object chosen in the catalogue, then the ones used last.
    pub recent: Vec<String>,
    /// Can a tile go where the click was, else why not.
    pub tile_here: Result<TileKey, &'static str>,
    /// The bay tool and junction making need the models (no 3D view in the tests).
    pub assets: bool,
    /// The tile clicked has changes and a saved file to go back to.
    pub tile_changed: bool,
}

impl Facts {
    pub fn of(ed: &Editor, lib: &Library, t: Target, ground: Option<DVec3>, recent: &[String], assets: bool) -> Facts {
        let sels = ed.selection();
        let mut f = Facts {
            selected: sels.len(),
            objects: sels.iter().filter(|s| !matches!(s, Sel::Spline(..))).count(),
            splines: sels.iter().filter(|s| matches!(s, Sel::Spline(..))).count(),
            clip: ed.has_clip(),
            in_group: ed.selected_group().is_some(),
            grouped: ed.selection_grouped(),
            hidden: ed.view_marks.hidden.len(),
            locked: ed.view_marks.locked.len(),
            cordon: ed.hammer.cordon.active(),
            tiles: ed.doc.as_ref().map(|d| d.tiles.len()).unwrap_or(0),
            assets,
            tile_here: Err(""),
            file: None,
            category: None,
            tree: false,
            hanging: false,
            tilted: false,
            turned: false,
            scaled: false,
            next: false,
            prev: false,
            straight: false,
            rows: false,
            road_here: false,
            recent: Vec::new(),
            tile_changed: false,
        };
        // (what the catalogue has chosen goes first, then the last used, each once)
        for r in ed.object_type.iter().chain(recent.iter()) {
            if !f.recent.iter().any(|x: &String| x.eq_ignore_ascii_case(r)) && f.recent.len() < 8 {
                f.recent.push(r.clone());
            }
        }
        if let Some(g) = ground {
            f.road_here = ed.road_at(g.truncate()).is_some();
            f.tile_here = ed.tile_addable(g.truncate());
        }
        let Some(doc) = ed.doc.as_ref() else { return f };
        if let Target::Ground(_, k) = t {
            f.tile_changed = crate::tile_revert::can_revert(doc, k);
        }
        match t {
            Target::Object(Sel::Object(k, id)) => {
                if let Some(o) = crate::selection::any_object(doc, k, id) {
                    f.file = Some(o.file.clone());
                    f.hanging = o.parent_id.is_some();
                    f.tilted = o.rot[1].abs() > 1e-9 || o.rot[2].abs() > 1e-9;
                    f.turned = f.tilted || o.rot[0].abs() > 1e-9;
                    f.scaled = (crate::scaled::base_of(&o.file).1 - glam::DVec3::ONE).abs().max_element() > 1e-6;
                }
            }
            Target::Object(Sel::Attached(k, id)) => f.file = doc.attachment(k, id).map(|a| a.file.clone()),
            Target::Spline(k, id) => {
                if let Some(s) = doc.spline(k, id) {
                    f.file = Some(s.file.clone());
                    f.next = s.next_id != 0;
                    f.straight = s.radius == 0.0;
                    f.rows = !crate::rows::rows_on(doc, k, id).is_empty();
                }
                f.prev = ed.joinable_previous(k, id).is_some();
            }
            _ => {}
        }
        if let Some(a) = f.file.as_ref().and_then(|file| lib.find(file)) {
            f.category = Some(a.category);
            f.tree = a.category == Category::Trees;
        }
        f
    }
}

fn on(d: Do, why: Option<&'static str>) -> Item {
    Item::Do(d, why)
}

fn ok(d: Do) -> Item {
    Item::Do(d, None)
}

/// `why` when `cond` fails.
fn unless(cond: bool, why: &'static str) -> Option<&'static str> {
    (!cond).then_some(why)
}

/// The menu for `t`.
pub fn items(t: &Target, f: &Facts) -> Vec<Item> {
    let mut v = Vec::new();
    match *t {
        Target::Object(sel) => {
            edit_block(&mut v, f);
            v.push(Item::Sep);
            v.push(Item::Sub(trc("button", "Select"), Icon::SelectAll, tr("Select more things like this one"), vec![ok(Do::AlikeTile), ok(Do::AlikeMap)]));
            if matches!(sel, Sel::Object(..)) {
                v.push(Item::Sub(tr("Replace with"), Icon::Swap, tr("Another object in its place: search the catalogue"), vec![Item::Panel(Panel::Replace(f.category.unwrap_or(Category::Objects)))]));
                v.push(Item::Sub(tr("Align"), Icon::LineUp, tr("Turn, lean and line up"), align_one(f)));
                if f.hanging {
                    v.push(on(Do::OntoRoad, Some(tr("It hangs on another object"))));
                } else {
                    v.push(ok(Do::OntoRoad));
                }
                v.push(on(Do::LevelUnder, unless(!f.tree && !f.hanging, tr("Not under a tree or a hanging object"))));
                v.push(ok(Do::ToGround));
            } else {
                v.push(Item::Sub(tr("Replace with"), Icon::Swap, tr("Another object in its place: search the catalogue"), vec![Item::Panel(Panel::Replace(f.category.unwrap_or(Category::Objects)))]));
                v.push(ok(Do::LeanSurface));
                v.push(ok(Do::OffRoad));
            }
            group_block(&mut v, f);
            view_marks_block(&mut v);
            v.push(Item::Sep);
            if matches!(sel, Sel::Object(..)) {
                v.push(ok(Do::CrossingEditor));
            }
            if let Some(file) = &f.file {
                if matches!(sel, Sel::Object(..)) {
                    v.push(ok(Do::Looks(file.clone())));
                }
                if crate::building_gen::is_generated(file) {
                    v.push(ok(Do::ExportBuilding(file.clone(), false)));
                    v.push(ok(Do::ExportBuilding(file.clone(), true)));
                }
                v.push(ok(Do::Reveal(file.clone())));
            }
            v.push(ok(Do::ExportModel));
            v.push(Item::Sub(tr("Properties"), Icon::Info, tr("What it is: its type, file, place and size"), vec![Item::Panel(Panel::Facts)]));
            v.push(Item::Sep);
            v.push(ok(Do::GoTo));
            v.push(ok(Do::Delete));
        }
        Target::Spline(k, id) => {
            edit_block(&mut v, f);
            v.push(Item::Sep);
            v.push(Item::Sub(trc("button", "Select"), Icon::SelectAll, tr("Select more things like this one"), vec![ok(Do::WholeRoad), ok(Do::AlikeTile), ok(Do::AlikeMap)]));
            v.push(on(Do::Reverse, unless(!f.rows, tr("Remove the rows of objects along it first (they are measured from its start)"))));
            v.push(on(Do::SplitHere, unless(f.road_here, tr("Right-click on the road itself to cut it there"))));
            v.push(on(Do::JoinNext, unless(f.next, tr("Nothing is joined at its end"))));
            v.push(on(Do::JoinPrev, unless(f.prev, tr("Nothing runs on into its start"))));
            v.push(Item::Sub(tr("Road type"), Icon::Swap, tr("Another road type for the selected roads: search the catalogue"), vec![Item::Panel(Panel::Retype)]));
            v.push(Item::Sub(
                tr("Shape"),
                Icon::Straighten,
                tr("Straighten it, even its slope, lay it on the ground"),
                vec![on(Do::Straighten, unless(!f.straight, tr("It is straight already"))), ok(Do::EvenSlope), ok(Do::LayOnGround), ok(Do::CloseGaps), ok(Do::CompleteTo), ok(Do::PolygonFromSplines), ok(Do::AiPathsObject)],
            ));
            v.push(Item::Sub(tr("Height and grade"), Icon::Slope, tr("Heights, gradients, cant and headings at its two ends"), vec![Item::Panel(Panel::Ends(k, id))]));
            v.push(Item::Sub(tr("Objects along it"), Icon::Fence, tr("Rows of lamps, posts or trees along the road"), vec![Item::Panel(Panel::Rows)]));
            let needs = if !f.assets { Some(tr("The models are not loaded yet")) } else { None };
            v.push(on(Do::JunctionHere, needs));
            v.push(on(Do::BayHere, needs.or(unless(f.road_here, tr("Right-click on the road where the bay is to be")))));
            if let Some(file) = &f.file {
                v.push(ok(Do::SplineEditor(file.clone())));
                v.push(ok(Do::CopyProfile(file.clone())));
            }
            group_block(&mut v, f);
            view_marks_block(&mut v);
            v.push(Item::Sep);
            if let Some(file) = &f.file {
                v.push(ok(Do::Reveal(file.clone())));
            }
            v.push(ok(Do::ExportModel));
            v.push(Item::Sub(tr("Properties"), Icon::Info, tr("What it is: its type, file, place and size"), vec![Item::Panel(Panel::Facts)]));
            v.push(Item::Sep);
            v.push(ok(Do::GoTo));
            v.push(ok(Do::Delete));
        }
        Target::Many(_) => {
            edit_block(&mut v, f);
            v.push(Item::Sep);
            if f.objects > 0 {
                v.push(Item::Sub(tr("Align"), Icon::LineUp, tr("Turn, lean and line up"), align_many(f)));
                v.push(Item::Sub(tr("Replace with"), Icon::Swap, tr("Another object in its place: search the catalogue"), vec![Item::Panel(Panel::Replace(Category::Objects))]));
                v.push(ok(Do::ToGround));
            }
            if f.splines > 0 {
                let mut roads = vec![ok(Do::Reverse), ok(Do::LayOnGround), ok(Do::CloseGaps), on(Do::EvenSlope, unless(f.splines > 1, tr("Needs two or more roads in one chain"))), ok(Do::CompleteTo), ok(Do::PolygonFromSplines), ok(Do::AiPathsObject)];
                roads.push(Item::Sub(tr("Road type"), Icon::Swap, tr("Another road type for the selected roads: search the catalogue"), vec![Item::Panel(Panel::Retype)]));
                v.push(Item::Sub(tr("Roads"), Icon::Road, tr("What can be done to the selected roads"), roads));
            }
            group_block(&mut v, f);
            view_marks_block(&mut v);
            v.push(Item::Sep);
            v.push(ok(Do::SavePreset));
            v.push(ok(Do::ExportModel));
            v.push(Item::Sep);
            v.push(ok(Do::GoTo));
            v.push(ok(Do::Delete));
            v.push(ok(Do::Deselect));
        }
        Target::Ground(g, k) => {
            let _ = g;
            v.push(on(Do::Paste, unless(f.clip, tr("Nothing copied yet"))));
            place_block(&mut v, f);
            v.push(Item::Sub(tr("Level the ground here"), Icon::Flatten, tr("The ground round the click made level, this far out"), LEVEL_SIZES.iter().map(|r| ok(Do::Level(*r))).collect()));
            v.push(ok(Do::Measure));
            v.push(ok(Do::DrawPolygon));
            v.push(Item::Sep);
            view_block(&mut v);
            v.push(Item::Sub(
                tr("Tile"),
                Icon::Tiles,
                tr("The tile the click was on"),
                vec![
                    ok(Do::TilePick(k)),
                    ok(Do::TileExport(k)),
                    on(Do::TileRevert(k), unless(f.tile_changed, tr("No changes since it was saved"))),
                    on(Do::TileRemove(k), unless(f.tiles > 1, tr("A map needs at least one tile"))),
                ],
            ));
            marks_block(&mut v, f);
            v.push(Item::Sep);
            v.push(ok(Do::SelectAll));
        }
        Target::Beyond(_) => {
            v.push(on(Do::AddTile, f.tile_here.err().filter(|e| !e.is_empty())));
            v.push(Item::Sep);
            view_block(&mut v);
            marks_block(&mut v, f);
        }
        Target::Nothing => {
            v.push(on(Do::Paste, Some(tr("Right-click on the ground to paste there"))));
            marks_block(&mut v, f);
            v.push(ok(Do::SelectAll));
        }
    }
    v
}

/// Copy, cut, paste, duplicate: the top of a selection's menu.
fn edit_block(v: &mut Vec<Item>, f: &Facts) {
    v.push(ok(Do::Copy));
    v.push(ok(Do::Cut));
    v.push(on(Do::Paste, unless(f.clip, tr("Nothing copied yet"))));
    v.push(ok(Do::Duplicate));
    v.push(ok(Do::PasteSpecial));
}

/// Hide, hide the rest, lock, cordon: the selection's ways of being looked at.
fn view_marks_block(v: &mut Vec<Item>) {
    v.push(Item::Sub(tr("Visibility"), Icon::Visible, tr("Hide it, hide everything else, lock it, cut the view down to it"), vec![ok(Do::Hide), ok(Do::HideOthers), ok(Do::Lock), Item::Sep, ok(Do::CordonToSelection)]));
}

fn group_block(v: &mut Vec<Item>, f: &Facts) {
    if f.grouped {
        v.push(ok(Do::Ungroup));
    } else {
        v.push(on(Do::Group, unless(f.selected >= 2 && !f.in_group, tr("Select two or more things to group them"))));
    }
}

fn align_one(f: &Facts) -> Vec<Item> {
    vec![
        ok(Do::LeanGround),
        ok(Do::LeanSurface),
        on(Do::Upright, unless(f.tilted, tr("It stands upright already"))),
        ok(Do::AlongRoad),
        ok(Do::Randomize),
        Item::Sep,
        on(Do::ResetRotation, unless(f.turned, tr("It is not turned"))),
        on(Do::ResetScale, unless(f.scaled, tr("It is not scaled"))),
    ]
}

fn align_many(f: &Facts) -> Vec<Item> {
    let three = unless(f.objects > 2, tr("Needs three or more objects"));
    let two = unless(f.selected > 1, tr("Needs two or more things"));
    vec![
        on(Do::LineUp, three),
        on(Do::SpaceEvenly, three),
        on(Do::SameEast, two),
        on(Do::SameNorth, two),
        Item::Sep,
        on(Do::SameHeading, unless(f.objects > 1, tr("Needs two or more objects"))),
        ok(Do::AlongRoad),
        ok(Do::RandomHeadings),
        ok(Do::Randomize),
        Item::Sep,
        ok(Do::LeanGround),
        ok(Do::LeanSurface),
        ok(Do::Upright),
        ok(Do::ResetRotation),
        ok(Do::ResetScale),
    ]
}

/// "Place here": the object chosen in the catalogue and the ones used last.
fn place_block(v: &mut Vec<Item>, f: &Facts) {
    match f.recent.len() {
        0 => v.push(Item::Sub(tr("Place here"), Icon::Objects, tr("The object chosen in the catalogue or one used lately, put where the click was"), vec![on(Do::PlaceHere(String::new()), Some(tr("Pick an object in the catalogue first")))])),
        _ => v.push(Item::Sub(tr("Place here"), Icon::Objects, tr("The object chosen in the catalogue or one used lately, put where the click was"), f.recent.iter().map(|r| ok(Do::PlaceHere(r.clone()))).collect())),
    }
}

/// The camera and the coordinates of the point.
fn view_block(v: &mut Vec<Item>) {
    let mut cam = vec![ok(Do::Pivot), Item::Sep];
    cam.extend(EYE_HEIGHTS.iter().map(|h| ok(Do::EyeHeight(*h))));
    cam.push(Item::Panel(Panel::EyeHeight));
    v.push(Item::Sub(tr("Camera"), Icon::Camera, tr("Look at this point from above, or turn round it"), cam));
    v.push(Item::Sub(tr("Copy coordinates"), Icon::Copy, tr("Where the click was, to the clipboard"), vec![ok(Do::CopyCoords(Coords::Map)), ok(Do::CopyCoords(Coords::Tile))]));
}

fn marks_block(v: &mut Vec<Item>, f: &Facts) {
    if f.hidden > 0 || f.locked > 0 || f.cordon {
        v.push(Item::Sep);
    }
    if f.cordon {
        v.push(ok(Do::CordonOff));
    }
    if f.hidden > 0 {
        v.push(ok(Do::ShowHidden));
    }
    if f.locked > 0 {
        v.push(ok(Do::UnlockAll));
    }
}

/// Every entry of a menu, submenus opened (the tests' view of it).
#[cfg(test)]
pub fn flat(items: &[Item]) -> Vec<(Do, Option<&'static str>)> {
    let mut out = Vec::new();
    for i in items {
        match i {
            Item::Do(d, why) => out.push((d.clone(), *why)),
            Item::Sub(_, _, _, sub) => out.extend(flat(sub)),
            Item::Panel(_) | Item::Sep => {}
        }
    }
    out
}
