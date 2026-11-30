//! Table saw packing: every cut runs edge to edge through the piece of material it splits
//! (guillotine cuts), with the saw's kerf between neighbours.
//!
//! Each free rectangle is a physically separate piece of material once the cuts before it are
//! made, so the cuts come out in an order that can be followed at the saw.

use crate::model::Rect;

/// Lengths closer than this count as equal.
pub const EPS: f64 = 1e-6;

/// Something to place: an index the caller understands, its size, and the turns allowed.
#[derive(Clone, Debug)]
pub struct Item {
    pub key: usize,
    pub length: f64,
    pub width: f64,
    pub turns: Vec<bool>,
}

impl Item {
    /// Its size on the sheet when `turned`.
    pub fn laid(&self, turned: bool) -> (f64, f64) {
        if turned {
            (self.width, self.length)
        } else {
            (self.length, self.width)
        }
    }
}

/// How a free rectangle is chosen for an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// The free rectangle with the least area left over.
    BestArea,
    /// The free rectangle whose shorter leftover side is smallest.
    BestShortSide,
}

/// Which of the two cuts round a placed item is made first (the first runs right through the
/// free rectangle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    /// Keep the bigger leftover in one piece.
    MaxArea,
    /// Cut along the shorter leftover first.
    ShorterAxis,
    /// Always rip along the sheet's length first (strips across the width).
    Rip,
    /// Always cross-cut first.
    Cross,
}

/// One saw cut, in the order it is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

/// One sheet being filled.
#[derive(Clone, Debug)]
pub struct SheetPack {
    pub free: Vec<Rect>,
    pub cuts: Vec<Segment>,
    /// (item key, where, turned)
    pub placed: Vec<(usize, Rect, bool)>,
    kerf: f64,
}

impl SheetPack {
    /// An empty sheet whose usable area is `usable` (the sheet less its edge trim).
    pub fn new(usable: Rect, kerf: f64) -> Self {
        Self {
            free: vec![usable],
            cuts: Vec::new(),
            placed: Vec::new(),
            kerf,
        }
    }

    /// The best free rectangle and turn for `item`, with its score (lower is better).
    pub fn choose(&self, item: &Item, fit: Fit) -> Option<(usize, bool, f64)> {
        let mut best: Option<(usize, bool, f64)> = None;
        for (i, f) in self.free.iter().enumerate() {
            for &turned in &item.turns {
                let (l, w) = item.laid(turned);
                if l > f.length + EPS || w > f.width + EPS {
                    continue;
                }
                let score = match fit {
                    Fit::BestArea => f.length * f.width - l * w,
                    Fit::BestShortSide => (f.length - l).min(f.width - w),
                };
                if best.is_none_or(|(_, _, s)| score < s - EPS) {
                    best = Some((i, turned, score));
                }
            }
        }
        best
    }

    /// Places `item` in the corner of free rectangle `at`, turned or not, and makes the cuts
    /// that free it.
    pub fn place(&mut self, item: &Item, at: usize, turned: bool, split: Split) {
        let f = self.free.swap_remove(at);
        let (l, w) = item.laid(turned);
        let right = f.length - l;
        let below = f.width - w;
        let rip_first = match split {
            Split::Rip => true,
            Split::Cross => false,
            // Ripping first keeps the strip below whole: its area is f.length * below.
            Split::MaxArea => f.length * below >= f.width * right,
            Split::ShorterAxis => right < below,
        };
        let k = self.kerf;
        if rip_first {
            if below > EPS {
                self.cut(f.x, f.y + w, f.x + f.length, f.y + w);
                self.keep(Rect {
                    x: f.x,
                    y: f.y + w + k,
                    length: f.length,
                    width: below - k,
                });
            }
            if right > EPS {
                self.cut(f.x + l, f.y, f.x + l, f.y + w);
                self.keep(Rect {
                    x: f.x + l + k,
                    y: f.y,
                    length: right - k,
                    width: w,
                });
            }
        } else {
            if right > EPS {
                self.cut(f.x + l, f.y, f.x + l, f.y + f.width);
                self.keep(Rect {
                    x: f.x + l + k,
                    y: f.y,
                    length: right - k,
                    width: f.width,
                });
            }
            if below > EPS {
                self.cut(f.x, f.y + w, f.x + l, f.y + w);
                self.keep(Rect {
                    x: f.x,
                    y: f.y + w + k,
                    length: l,
                    width: below - k,
                });
            }
        }
        self.placed.push((
            item.key,
            Rect {
                x: f.x,
                y: f.y,
                length: l,
                width: w,
            },
            turned,
        ));
    }

    fn cut(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        self.cuts.push(Segment { x1, y1, x2, y2 });
    }

    /// Keeps a leftover the kerf did not eat.
    fn keep(&mut self, r: Rect) {
        if r.length > EPS && r.width > EPS {
            self.free.push(r);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(key: usize, length: f64, width: f64) -> Item {
        Item {
            key,
            length,
            width,
            turns: vec![false, true],
        }
    }

    fn sheet() -> SheetPack {
        SheetPack::new(
            Rect {
                x: 0.0,
                y: 0.0,
                length: 1000.0,
                width: 500.0,
            },
            3.0,
        )
    }

    #[test]
    fn a_piece_the_size_of_the_sheet_needs_no_cut() {
        let mut s = sheet();
        let i = item(0, 1000.0, 500.0);
        let (at, turned, _) = s.choose(&i, Fit::BestArea).unwrap();
        s.place(&i, at, turned, Split::Rip);
        assert!(s.cuts.is_empty());
        assert!(s.free.is_empty());
    }

    #[test]
    fn ripping_first_cuts_right_across_then_frees_the_strip() {
        let mut s = sheet();
        let i = item(0, 400.0, 200.0);
        s.place(&i, 0, false, Split::Rip);
        assert_eq!(
            s.cuts,
            vec![
                Segment {
                    x1: 0.0,
                    y1: 200.0,
                    x2: 1000.0,
                    y2: 200.0
                },
                Segment {
                    x1: 400.0,
                    y1: 0.0,
                    x2: 400.0,
                    y2: 200.0
                },
            ]
        );
        // The kerf is taken from each leftover.
        assert!(s.free.contains(&Rect {
            x: 0.0,
            y: 203.0,
            length: 1000.0,
            width: 297.0
        }));
        assert!(s.free.contains(&Rect {
            x: 403.0,
            y: 0.0,
            length: 597.0,
            width: 200.0
        }));
    }

    #[test]
    fn cross_cutting_first_keeps_the_column_beside() {
        let mut s = sheet();
        s.place(&item(0, 400.0, 200.0), 0, false, Split::Cross);
        assert_eq!(
            s.cuts[0],
            Segment {
                x1: 400.0,
                y1: 0.0,
                x2: 400.0,
                y2: 500.0
            }
        );
        assert!(s.free.contains(&Rect {
            x: 403.0,
            y: 0.0,
            length: 597.0,
            width: 500.0
        }));
        assert!(s.free.contains(&Rect {
            x: 0.0,
            y: 203.0,
            length: 400.0,
            width: 297.0
        }));
    }

    #[test]
    fn a_piece_too_big_either_way_has_no_place() {
        let s = sheet();
        assert!(s.choose(&item(0, 1200.0, 100.0), Fit::BestArea).is_none());
    }

    #[test]
    fn a_piece_turns_when_only_turned_fits_and_turning_is_allowed() {
        let s = sheet();
        let tall = item(0, 300.0, 800.0);
        assert_eq!(s.choose(&tall, Fit::BestArea).map(|c| c.1), Some(true));
        let locked = Item {
            turns: vec![false],
            ..tall
        };
        assert!(s.choose(&locked, Fit::BestArea).is_none());
    }

    #[test]
    fn placed_pieces_never_overlap_and_stay_kerf_apart() {
        let mut s = sheet();
        for k in 0..12 {
            let i = item(k, 230.0, 110.0);
            if let Some((at, turned, _)) = s.choose(&i, Fit::BestShortSide) {
                s.place(&i, at, turned, Split::ShorterAxis);
            }
        }
        assert!(s.placed.len() >= 12 - 2, "most fit: {}", s.placed.len());
        for (i, (_, a, _)) in s.placed.iter().enumerate() {
            assert!(a.x >= -EPS && a.y >= -EPS);
            assert!(a.x + a.length <= 1000.0 + EPS && a.y + a.width <= 500.0 + EPS);
            for (_, b, _) in &s.placed[i + 1..] {
                let apart = a.x + a.length + 3.0 <= b.x + EPS
                    || b.x + b.length + 3.0 <= a.x + EPS
                    || a.y + a.width + 3.0 <= b.y + EPS
                    || b.y + b.width + 3.0 <= a.y + EPS;
                assert!(apart, "{a:?} and {b:?} are closer than the kerf");
            }
        }
    }
}
