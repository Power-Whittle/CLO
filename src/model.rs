//! What PowerWhittle sends (a [`Request`]) and what comes back (a [`Plan`]).
//!
//! Every length is in millimetres; PowerWhittle converts to and from the job's units. A sheet's
//! **length** runs along X and its **width** along Y. A piece's length is its long way as the
//! person typed it; grain "along length" means the material's grain runs down the piece's length.

use serde::{Deserialize, Serialize};

/// One optimize run.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Request {
    pub pieces: Vec<Piece>,
    pub stock: Vec<Stock>,
    pub settings: Settings,
    /// The machine's bed (X by Y). `None`: the machine gives no bed, so nothing goes to the CNC.
    pub bed: Option<Size>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Size {
    pub length: f64,
    pub width: f64,
}

/// A line of the cut list: `qty` copies of one piece.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Piece {
    /// PowerWhittle's id for the line; the plan names pieces by it.
    pub id: String,
    pub name: String,
    pub qty: u32,
    pub length: f64,
    pub width: f64,
    /// Material and thickness pick the stock it can come from.
    pub material: String,
    pub thickness: f64,
    pub grain: PieceGrain,
    pub size_is: SizeIs,
    pub banding: Banding,
    pub cut_on: CutOn,
    /// The piece is a shape that is not a plain rectangle (or has toolpaths): only a router
    /// can finish it.
    pub shaped: bool,
}

impl Default for Piece {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            qty: 1,
            length: 0.0,
            width: 0.0,
            material: String::new(),
            thickness: 0.0,
            grain: PieceGrain::Either,
            size_is: SizeIs::Finished,
            banding: Banding::default(),
            cut_on: CutOn::Preference,
            shaped: false,
        }
    }
}

/// Which way the material's grain must run on the piece.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PieceGrain {
    Length,
    Width,
    #[default]
    Either,
}

/// Whether the typed size is the size wanted at the end, or the size to cut.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SizeIs {
    #[default]
    Finished,
    Cut,
}

/// Edge banding thickness on each edge, 0 for none. The two **long** edges run down the
/// piece's length (banding there makes it narrower); the two **end** edges are across it.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Banding {
    pub long: [f64; 2],
    pub end: [f64; 2],
}

/// Where one piece is cut: its own choice, or the run's cut preference.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CutOn {
    Saw,
    Cnc,
    #[default]
    Preference,
}

/// A stock size the person has: `count` sheets or boards of it.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Stock {
    pub id: String,
    pub material: String,
    pub thickness: f64,
    pub length: f64,
    pub width: f64,
    /// How many there are; 0 means as many as needed.
    pub count: u32,
    pub grain: StockGrain,
    /// Places on this sheet to work around (a knot, a split, a figure to save), in sheet
    /// millimetres from its corner. Given for one particular sheet, so `count` is then 1.
    pub areas: Vec<Area>,
    /// A slab's real edge, in sheet millimetres from its corner: nothing is placed outside
    /// it, though saw cuts may run through what is. Empty for a sheet.
    pub outline: Vec<[f64; 2]>,
}

impl Default for Stock {
    fn default() -> Self {
        Self {
            id: String::new(),
            material: String::new(),
            thickness: 0.0,
            length: 0.0,
            width: 0.0,
            count: 0,
            grain: StockGrain::None,
            areas: Vec::new(),
            outline: Vec::new(),
        }
    }
}

/// A place on a sheet to work around: a rectangle or an ellipse, turned by `angle`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Area {
    pub kind: AreaKind,
    pub shape: AreaShape,
    /// Its centre, from the sheet's corner.
    pub x: f64,
    pub y: f64,
    /// Its size before it is turned: along X, along Y.
    pub length: f64,
    pub width: f64,
    /// Turned anticlockwise, degrees.
    pub angle: f64,
}

impl Area {
    /// The box round it once turned, grown by `margin` on every side.
    pub fn bounds(&self, margin: f64) -> Rect {
        let (sin, cos) = self.angle.to_radians().sin_cos();
        let (a, b) = (self.length / 2.0, self.width / 2.0);
        let (hx, hy) = match self.shape {
            AreaShape::Rectangle => (
                (a * cos).abs() + (b * sin).abs(),
                (a * sin).abs() + (b * cos).abs(),
            ),
            AreaShape::Ellipse => (
                ((a * cos).powi(2) + (b * sin).powi(2)).sqrt(),
                ((a * sin).powi(2) + (b * cos).powi(2)).sqrt(),
            ),
        };
        let m = margin.max(0.0);
        Rect {
            x: self.x - hx - m,
            y: self.y - hy - m,
            length: 2.0 * (hx + m),
            width: 2.0 * (hy + m),
        }
    }
}

/// What may happen to an area.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AreaKind {
    /// Waste (a knot, a split): no piece may hold it, but saw cuts may run through it.
    #[default]
    Scrap,
    /// Comes off whole: no piece holds it and no cut crosses it.
    Keep,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AreaShape {
    #[default]
    Rectangle,
    Ellipse,
}

/// Which way the stock's grain runs.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StockGrain {
    Length,
    Width,
    #[default]
    None,
}

/// The run's settings (the add-on's settings page).
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub preference: Preference,
    /// Ticked goals in priority order. Empty means least waste.
    pub optimize_for: Vec<Goal>,
    pub saw_kerf: f64,
    /// The bit that cuts the CNC parts out: the gap left between them.
    pub bit_diameter: f64,
    /// Trimmed off every edge of a sheet before anything is cut from it.
    pub edge_trim: f64,
    /// Kept clear round the parts on a CNC blank, for clamps.
    pub clamp_margin: f64,
    /// Added to both sizes of every saw piece, to trim to size later.
    pub extra_for_trimming: f64,
    /// Leftovers smaller than this either way are scrap, not offcuts.
    pub min_offcut: f64,
    /// Kept clear round every area, on top of the area itself.
    pub area_margin: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            preference: Preference::Either,
            optimize_for: vec![Goal::LeastWaste],
            saw_kerf: 3.175,
            bit_diameter: 6.35,
            edge_trim: 0.0,
            clamp_margin: 12.7,
            extra_for_trimming: 0.0,
            min_offcut: 50.0,
            area_margin: 6.35,
        }
    }
}

/// Cut preference.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Preference {
    /// Whichever wastes least.
    #[default]
    Either,
    PreferSaw,
    CncOnly,
    SawOnly,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Goal {
    LeastWaste,
    FewestCuts,
    FewestSheets,
}

/// Where a piece ended up being cut.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    Saw,
    Cnc,
}

/// A rectangle on a sheet or blank: X along its length, Y along its width.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub length: f64,
    pub width: f64,
}

/// One copy of a piece, placed.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Placement {
    pub piece: String,
    /// Which copy, from 1.
    pub copy: u32,
    pub at: Rect,
    /// Turned a quarter: the piece's length runs along the sheet's width.
    pub turned: bool,
    /// The size it is cut at, which can differ from the typed size (banding, trimming).
    pub cut: Size,
    pub route: Route,
}

/// One straight saw cut, edge to edge through the piece of material it splits.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub struct Cut {
    /// Cut order on this sheet, from 1.
    pub order: u32,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// A bed-sized piece cut on the saw and then carved on the CNC.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Blank {
    /// "A", "B", ...
    pub label: String,
    /// Where the blank sits on its saw sheet.
    pub at: Rect,
    /// Its CNC parts, placed on the blank (0, 0 at its corner).
    pub parts: Vec<Placement>,
}

/// One sheet or board of stock and everything cut from it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Sheet {
    pub stock: String,
    /// Which of that stock, from 1.
    pub number: u32,
    pub size: Size,
    pub grain: StockGrain,
    pub pieces: Vec<Placement>,
    pub blanks: Vec<Blank>,
    pub cuts: Vec<Cut>,
    pub offcuts: Vec<Rect>,
    /// The keep areas, with their margins, as they come off whole.
    pub kept: Vec<Rect>,
    /// Share of the sheet that ends up as scrap (not pieces, blanks or offcuts), 0 to 1.
    pub waste: f64,
}

/// Why a copy of a piece was not placed.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    /// No stock of its material and thickness.
    NoStock,
    /// Bigger than every stock it could come from (grain counted).
    TooBigForStock,
    /// Every sheet of its stock is used up.
    OutOfStock,
    /// It must go on the CNC but is bigger than the bed.
    TooBigForBed,
    /// Its size after banding and trimming is nothing.
    NoSize,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Unplaced {
    pub piece: String,
    pub copy: u32,
    pub reason: Reason,
}

/// Something the person should know that did not stop the plan.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Note {
    /// A shaped piece is cut on the saw as its outline's rectangle; the shape is left to do.
    ShapedOnSaw { piece: String },
    /// No bed is known, so nothing could go on the CNC.
    NoBed,
}

/// The answer.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Plan {
    /// The format this engine answers in ([`crate::FORMAT`]), so PowerWhittle can tell an
    /// add-on too old for what it asked.
    pub format: u32,
    pub sheets: Vec<Sheet>,
    pub unplaced: Vec<Unplaced>,
    pub notes: Vec<Note>,
    pub total_cuts: u32,
}
