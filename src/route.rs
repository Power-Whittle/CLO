//! Where each copy of a piece is cut: table saw, CNC, or (under Either) whichever leaves less
//! waste once the CNC blanks are known.

use crate::guillotine::EPS;
use crate::model::{CutOn, Note, Piece, Preference, Reason, Route, Settings, Size, StockGrain};
use crate::orient::turns;
use crate::size::cut_size;

/// The decision for one copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Saw,
    Cnc,
    /// A plain rectangle under Either: the saw, unless it fits in room left on a CNC blank.
    Flex,
    Not(Reason),
}

/// The bed's area the parts may use: the bed less the clamp margin all round.
pub fn usable_bed(bed: Option<Size>, settings: &Settings) -> Option<Size> {
    let bed = bed?;
    let length = bed.length - 2.0 * settings.clamp_margin;
    let width = bed.width - 2.0 * settings.clamp_margin;
    (length > EPS && width > EPS).then_some(Size { length, width })
}

/// Whether `piece`, cut for the CNC, fits on the usable bed some allowed way round.
fn fits_bed(piece: &Piece, settings: &Settings, bed: Option<Size>, grain: StockGrain) -> bool {
    let (Some(bed), Some(size)) = (bed, cut_size(piece, settings, Route::Cnc)) else {
        return false;
    };
    turns(piece.grain, grain).iter().any(|&t| {
        let (l, w) = if t {
            (size.width, size.length)
        } else {
            (size.length, size.width)
        };
        l <= bed.length + EPS && w <= bed.width + EPS
    })
}

/// Decides one piece's way, adding any note worth telling. `bed` is the usable bed.
pub fn decide(
    piece: &Piece,
    settings: &Settings,
    bed: Option<Size>,
    grain: StockGrain,
    notes: &mut Vec<Note>,
) -> Way {
    let fits = fits_bed(piece, settings, bed, grain);
    let cnc_or = |otherwise: Way, notes: &mut Vec<Note>| {
        if fits {
            return Way::Cnc;
        }
        if bed.is_none() && !notes.contains(&Note::NoBed) {
            notes.push(Note::NoBed);
        }
        otherwise
    };
    let shaped_on_saw = |notes: &mut Vec<Note>| {
        let note = Note::ShapedOnSaw {
            piece: piece.id.clone(),
        };
        if piece.shaped && !notes.contains(&note) {
            notes.push(note);
        }
        Way::Saw
    };
    match (piece.cut_on, settings.preference) {
        (CutOn::Saw, _) | (CutOn::Preference, Preference::SawOnly) => shaped_on_saw(notes),
        (CutOn::Cnc, _) | (CutOn::Preference, Preference::CncOnly) => {
            cnc_or(Way::Not(Reason::TooBigForBed), notes)
        }
        (CutOn::Preference, Preference::PreferSaw | Preference::Either) if piece.shaped => {
            match cnc_or(Way::Saw, notes) {
                Way::Saw => shaped_on_saw(notes),
                way => way,
            }
        }
        (CutOn::Preference, Preference::PreferSaw) => Way::Saw,
        (CutOn::Preference, Preference::Either) if fits => Way::Flex,
        (CutOn::Preference, Preference::Either) => Way::Saw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BED: Option<Size> = Some(Size {
        length: 800.0,
        width: 400.0,
    });

    fn settings(preference: Preference) -> Settings {
        Settings {
            preference,
            clamp_margin: 0.0,
            ..Settings::default()
        }
    }

    fn piece(length: f64, width: f64, shaped: bool) -> Piece {
        Piece {
            id: "p".into(),
            length,
            width,
            shaped,
            ..Piece::default()
        }
    }

    fn way(p: &Piece, pref: Preference, bed: Option<Size>) -> (Way, Vec<Note>) {
        let mut notes = Vec::new();
        let s = settings(pref);
        let w = decide(p, &s, usable_bed(bed, &s), StockGrain::None, &mut notes);
        (w, notes)
    }

    #[test]
    fn usable_bed_loses_the_clamp_margin() {
        let s = Settings {
            clamp_margin: 10.0,
            ..Settings::default()
        };
        assert_eq!(
            usable_bed(BED, &s),
            Some(Size {
                length: 780.0,
                width: 380.0
            })
        );
        assert_eq!(usable_bed(None, &s), None);
    }

    #[test]
    fn either_sends_shapes_to_the_cnc_and_lets_rectangles_flex() {
        assert_eq!(
            way(&piece(300.0, 200.0, true), Preference::Either, BED).0,
            Way::Cnc
        );
        assert_eq!(
            way(&piece(300.0, 200.0, false), Preference::Either, BED).0,
            Way::Flex
        );
        assert_eq!(
            way(&piece(1000.0, 200.0, false), Preference::Either, BED).0,
            Way::Saw
        );
    }

    #[test]
    fn prefer_saw_keeps_rectangles_on_the_saw() {
        assert_eq!(
            way(&piece(300.0, 200.0, false), Preference::PreferSaw, BED).0,
            Way::Saw
        );
        assert_eq!(
            way(&piece(300.0, 200.0, true), Preference::PreferSaw, BED).0,
            Way::Cnc
        );
    }

    #[test]
    fn cnc_only_refuses_what_the_bed_cannot_hold() {
        // Matthew's example: 1000 x 1000 on an 800 x 400 bed.
        let big = piece(1000.0, 1000.0, false);
        assert_eq!(
            way(&big, Preference::CncOnly, BED).0,
            Way::Not(Reason::TooBigForBed)
        );
        // Turned, 350 x 700 fits 800 x 400.
        assert_eq!(
            way(&piece(350.0, 700.0, false), Preference::CncOnly, BED).0,
            Way::Cnc
        );
    }

    #[test]
    fn saw_only_notes_a_shape_left_to_finish() {
        let (w, notes) = way(&piece(300.0, 200.0, true), Preference::SawOnly, BED);
        assert_eq!(w, Way::Saw);
        assert_eq!(notes, vec![Note::ShapedOnSaw { piece: "p".into() }]);
    }

    #[test]
    fn a_shape_too_big_for_the_bed_goes_to_the_saw_with_a_note() {
        let (w, notes) = way(&piece(1000.0, 500.0, true), Preference::Either, BED);
        assert_eq!(w, Way::Saw);
        assert_eq!(notes, vec![Note::ShapedOnSaw { piece: "p".into() }]);
    }

    #[test]
    fn no_bed_means_no_cnc() {
        let (w, notes) = way(&piece(300.0, 200.0, true), Preference::Either, None);
        assert_eq!(w, Way::Saw);
        assert!(notes.contains(&Note::NoBed));
    }

    #[test]
    fn a_piece_set_to_the_cnc_ignores_the_preference() {
        let p = Piece {
            cut_on: CutOn::Cnc,
            ..piece(300.0, 200.0, false)
        };
        assert_eq!(way(&p, Preference::SawOnly, BED).0, Way::Cnc);
    }

    #[test]
    fn grain_can_stop_a_piece_turning_onto_the_bed() {
        let p = Piece {
            grain: crate::model::PieceGrain::Length,
            ..piece(350.0, 700.0, false)
        };
        let s = settings(Preference::CncOnly);
        let mut notes = Vec::new();
        let w = decide(&p, &s, usable_bed(BED, &s), StockGrain::Length, &mut notes);
        assert_eq!(w, Way::Not(Reason::TooBigForBed));
    }
}
