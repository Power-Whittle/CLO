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

/// Where an item goes: which free rectangle, turned or not, how far in from its corner
/// (past a scrap area), and how well it fits (lower is better).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    pub at: usize,
    pub turned: bool,
    pub score: f64,
    pub dx: f64,
    pub dy: f64,
}

/// One sheet being filled.
#[derive(Clone, Debug)]
pub struct SheetPack {
    pub free: Vec<Rect>,
    pub cuts: Vec<Segment>,
    /// (item key, where, turned)
    pub placed: Vec<(usize, Rect, bool)>,
    /// The keep areas (with margins), freed whole before anything else is cut.
    pub kept: Vec<Rect>,
    /// The scrap areas (with margins): no item may cover one, but cuts may cross it.
    scrap: Vec<Rect>,
    /// A slab's edge: nothing may be placed outside it.
    outline: Option<crate::outline::Outline>,
    kerf: f64,
}

impl SheetPack {
    /// An empty sheet whose usable area is `usable` (the sheet less its edge trim).
    pub fn new(usable: Rect, kerf: f64) -> Self {
        Self::with_areas(usable, kerf, &[], &[])
    }

    /// An empty sheet with areas to work around: each `keep` is cut free whole first, with no
    /// cut across it; no item may cover a `scrap`, though cuts may run through it.
    pub fn with_areas(usable: Rect, kerf: f64, keep: &[Rect], scrap: &[Rect]) -> Self {
        let mut s = Self {
            free: vec![usable],
            cuts: Vec::new(),
            placed: Vec::new(),
            kept: Vec::new(),
            scrap: scrap.iter().filter_map(|r| clip(r, &usable)).collect(),
            outline: None,
            kerf,
        };
        for k in keep {
            s.carve(k);
        }
        s
    }

    /// The same, on a slab: nothing is placed outside `outline`.
    pub fn inside(mut self, outline: Option<crate::outline::Outline>) -> Self {
        self.outline = outline;
        self
    }

    /// Whether `spot` is clear of scrap and inside the slab's edge.
    fn clear(&self, spot: &Rect) -> bool {
        !self.scrap.iter().any(|s| overlaps(s, spot))
            && self.outline.as_ref().is_none_or(|o| o.holds(spot))
    }

    /// On a slab, the first place along each row of `f` (a step apart) where an item laid
    /// `l` × `w` is inside the edge, as offsets from its corner.
    fn slab_offsets(&self, f: &Rect, l: f64, w: f64) -> Vec<(f64, f64)> {
        if self.outline.is_none() || l > f.length + EPS || w > f.width + EPS {
            return Vec::new();
        }
        let step = (l.min(w) / 8.0).clamp(3.0, 25.0);
        let mut out = Vec::new();
        let mut dy = 0.0;
        while dy <= f.width - w + EPS {
            let mut dx = 0.0;
            while dx <= f.length - l + EPS {
                let spot = Rect {
                    x: f.x + dx,
                    y: f.y + dy,
                    length: l,
                    width: w,
                };
                if self.clear(&spot) {
                    out.push((dx, dy));
                    break;
                }
                dx += step;
            }
            dy += step;
        }
        out
    }

    /// Cuts `keep` free of every free rectangle it lies in: a cut each side of it, then above
    /// and below it, none of them across it.
    fn carve(&mut self, keep: &Rect) {
        let k = self.kerf;
        let mut i = 0;
        while i < self.free.len() {
            let f = self.free[i];
            let Some(c) = clip(keep, &f) else {
                i += 1;
                continue;
            };
            self.free.swap_remove(i);
            let (right, top) = (c.x + c.length, c.y + c.width);
            let (f_right, f_top) = (f.x + f.length, f.y + f.width);
            if c.x - f.x > EPS {
                self.cut(c.x - k, f.y, c.x - k, f_top);
                self.keep(Rect {
                    x: f.x,
                    y: f.y,
                    length: c.x - k - f.x,
                    width: f.width,
                });
            }
            if f_right - right > EPS {
                self.cut(right, f.y, right, f_top);
                self.keep(Rect {
                    x: right + k,
                    y: f.y,
                    length: f_right - right - k,
                    width: f.width,
                });
            }
            if c.y - f.y > EPS {
                self.cut(c.x, c.y - k, right, c.y - k);
                self.keep(Rect {
                    x: c.x,
                    y: f.y,
                    length: c.length,
                    width: c.y - k - f.y,
                });
            }
            if f_top - top > EPS {
                self.cut(c.x, top, right, top);
                self.keep(Rect {
                    x: c.x,
                    y: top + k,
                    length: c.length,
                    width: f_top - top - k,
                });
            }
            self.kept.push(c);
            // the pieces just kept may still hold part of it: look at them too, from the start
            i = 0;
        }
    }

    /// The best free rectangle, turn and place for `item`.
    pub fn choose(&self, item: &Item, fit: Fit) -> Option<Choice> {
        let mut best: Option<Choice> = None;
        let k = self.kerf;
        for (i, f) in self.free.iter().enumerate() {
            // the corner, or just past a scrap area that is in the way
            let mut offsets = vec![(0.0, 0.0)];
            for s in self.scrap.iter().filter(|s| overlaps(s, f)) {
                let dx = (s.x + s.length + k - f.x).max(0.0);
                let dy = (s.y + s.width + k - f.y).max(0.0);
                offsets.extend([(dx, 0.0), (0.0, dy), (dx, dy)]);
            }
            for &turned in &item.turns {
                let (l, w) = item.laid(turned);
                let mut offsets = offsets.clone();
                offsets.extend(self.slab_offsets(f, l, w));
                for &(dx, dy) in &offsets {
                    let (room_l, room_w) = (f.length - dx, f.width - dy);
                    if l > room_l + EPS || w > room_w + EPS {
                        continue;
                    }
                    let spot = Rect {
                        x: f.x + dx,
                        y: f.y + dy,
                        length: l,
                        width: w,
                    };
                    if !self.clear(&spot) {
                        continue;
                    }
                    // a place past a scrap area wastes what is before it
                    let lost = dx * f.width + dy * (f.length - dx);
                    let score = match fit {
                        Fit::BestArea => room_l * room_w - l * w + lost,
                        Fit::BestShortSide => (room_l - l).min(room_w - w) + dx + dy,
                    };
                    if best.is_none_or(|b| score < b.score - EPS) {
                        best = Some(Choice {
                            at: i,
                            turned,
                            score,
                            dx,
                            dy,
                        });
                    }
                }
            }
        }
        best
    }

    /// Places `item` where `choice` says and makes the cuts that free it: first the cuts that
    /// leave what is before a scrap area aside (they may run through the scrap), then the two
    /// round the item.
    pub fn place(&mut self, item: &Item, choice: Choice, split: Split) {
        let mut f = self.free.swap_remove(choice.at);
        let k = self.kerf;
        if choice.dx > EPS {
            self.cut(f.x + choice.dx - k, f.y, f.x + choice.dx - k, f.y + f.width);
            self.keep(Rect {
                length: choice.dx - k,
                ..f
            });
            f.x += choice.dx;
            f.length -= choice.dx;
        }
        if choice.dy > EPS {
            self.cut(
                f.x,
                f.y + choice.dy - k,
                f.x + f.length,
                f.y + choice.dy - k,
            );
            self.keep(Rect {
                width: choice.dy - k,
                ..f
            });
            f.y += choice.dy;
            f.width -= choice.dy;
        }
        self.place_in(item, f, choice.turned, split);
    }

    /// Places `item` in the corner of free rectangle `f` (already taken out of the list).
    fn place_in(&mut self, item: &Item, f: Rect, turned: bool, split: Split) {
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
        if (x2 - x1).abs() < EPS && (y2 - y1).abs() < EPS {
            return;
        }
        self.cuts.push(Segment { x1, y1, x2, y2 });
    }

    /// Keeps a leftover the kerf did not eat.
    fn keep(&mut self, r: Rect) {
        if r.length > EPS && r.width > EPS {
            self.free.push(r);
        }
    }
}

/// Whether `a` and `b` share more than an edge.
pub fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.length - EPS
        && b.x < a.x + a.length - EPS
        && a.y < b.y + b.width - EPS
        && b.y < a.y + a.width - EPS
}

/// The part of `r` inside `within`, if any.
fn clip(r: &Rect, within: &Rect) -> Option<Rect> {
    let x = r.x.max(within.x);
    let y = r.y.max(within.y);
    let right = (r.x + r.length).min(within.x + within.length);
    let top = (r.y + r.width).min(within.y + within.width);
    (right - x > EPS && top - y > EPS).then_some(Rect {
        x,
        y,
        length: right - x,
        width: top - y,
    })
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

    /// The first free rectangle's corner, not turned.
    fn corner() -> Choice {
        Choice {
            at: 0,
            turned: false,
            score: 0.0,
            dx: 0.0,
            dy: 0.0,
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
        let c = s.choose(&i, Fit::BestArea).unwrap();
        s.place(&i, c, Split::Rip);
        assert!(s.cuts.is_empty());
        assert!(s.free.is_empty());
    }

    #[test]
    fn ripping_first_cuts_right_across_then_frees_the_strip() {
        let mut s = sheet();
        let i = item(0, 400.0, 200.0);
        s.place(&i, corner(), Split::Rip);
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
        s.place(&item(0, 400.0, 200.0), corner(), Split::Cross);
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
        assert_eq!(s.choose(&tall, Fit::BestArea).map(|c| c.turned), Some(true));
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
            if let Some(c) = s.choose(&i, Fit::BestShortSide) {
                s.place(&i, c, Split::ShorterAxis);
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
