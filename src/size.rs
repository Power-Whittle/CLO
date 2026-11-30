//! The size a piece is cut at.

use crate::model::{Piece, Route, Settings, Size, SizeIs};

/// The size to cut `piece` at when it goes by `route`, or `None` when nothing is left of it.
///
/// A finished size loses the edge banding on each banded edge (the long edges make it narrower,
/// the end edges shorter). Saw pieces then gain the extra for trimming on both sizes; the CNC
/// cuts to size, so its parts gain nothing.
pub fn cut_size(piece: &Piece, settings: &Settings, route: Route) -> Option<Size> {
    let (mut length, mut width) = (piece.length, piece.width);
    if piece.size_is == SizeIs::Finished {
        length -= piece.banding.end[0] + piece.banding.end[1];
        width -= piece.banding.long[0] + piece.banding.long[1];
    }
    if route == Route::Saw {
        length += settings.extra_for_trimming;
        width += settings.extra_for_trimming;
    }
    (length > 0.0 && width > 0.0).then_some(Size { length, width })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Banding;

    fn piece() -> Piece {
        Piece {
            length: 600.0,
            width: 300.0,
            banding: Banding {
                long: [1.0, 0.0],
                end: [2.0, 2.0],
            },
            ..Piece::default()
        }
    }

    #[test]
    fn finished_size_loses_banding() {
        let s = cut_size(&piece(), &Settings::default(), Route::Cnc).unwrap();
        assert_eq!(
            s,
            Size {
                length: 596.0,
                width: 299.0
            }
        );
    }

    #[test]
    fn cut_size_is_taken_as_typed() {
        let p = Piece {
            size_is: SizeIs::Cut,
            ..piece()
        };
        let s = cut_size(&p, &Settings::default(), Route::Cnc).unwrap();
        assert_eq!(
            s,
            Size {
                length: 600.0,
                width: 300.0
            }
        );
    }

    #[test]
    fn saw_pieces_gain_extra_for_trimming() {
        let settings = Settings {
            extra_for_trimming: 3.0,
            ..Settings::default()
        };
        let s = cut_size(&piece(), &settings, Route::Saw).unwrap();
        assert_eq!(
            s,
            Size {
                length: 599.0,
                width: 302.0
            }
        );
        let c = cut_size(&piece(), &settings, Route::Cnc).unwrap();
        assert_eq!(
            c,
            Size {
                length: 596.0,
                width: 299.0
            }
        );
    }

    #[test]
    fn nothing_left_is_none() {
        let p = Piece {
            width: 1.0,
            ..piece()
        };
        assert_eq!(cut_size(&p, &Settings::default(), Route::Cnc), None);
    }
}
