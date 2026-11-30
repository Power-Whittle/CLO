//! CNC packing: parts nest freely on a bed-sized blank (the router cuts round each one, so no
//! cut has to run edge to edge). Maximal rectangles, best short side fit.

use crate::guillotine::{EPS, Item};
use crate::model::Rect;

/// One blank being filled. Sizes include the bit's gap: the caller grows each part and the bin
/// by the bit diameter, so parts end up a bit apart and flush with the bin's edges.
#[derive(Clone, Debug)]
pub struct Bin {
    pub length: f64,
    pub width: f64,
    free: Vec<Rect>,
    /// (item key, where, turned)
    pub placed: Vec<(usize, Rect, bool)>,
}

impl Bin {
    pub fn new(length: f64, width: f64) -> Self {
        Self {
            length,
            width,
            free: vec![Rect {
                x: 0.0,
                y: 0.0,
                length,
                width,
            }],
            placed: Vec::new(),
        }
    }

    /// Places `item` if it fits; says whether it did.
    pub fn insert(&mut self, item: &Item) -> bool {
        let mut best: Option<(Rect, bool, f64, f64)> = None;
        for f in &self.free {
            for &turned in &item.turns {
                let (l, w) = item.laid(turned);
                if l > f.length + EPS || w > f.width + EPS {
                    continue;
                }
                let short = (f.length - l).min(f.width - w);
                let long = (f.length - l).max(f.width - w);
                let better = best.is_none_or(|(_, _, s, g)| {
                    short < s - EPS || (short < s + EPS && long < g - EPS)
                });
                if better {
                    let at = Rect {
                        x: f.x,
                        y: f.y,
                        length: l,
                        width: w,
                    };
                    best = Some((at, turned, short, long));
                }
            }
        }
        let Some((at, turned, _, _)) = best else {
            return false;
        };
        self.carve(at);
        self.placed.push((item.key, at, turned));
        true
    }

    /// Takes `used` out of every free rectangle it overlaps, keeping only the maximal ones.
    fn carve(&mut self, used: Rect) {
        let mut next = Vec::new();
        for f in self.free.drain(..) {
            if !overlaps(&f, &used) {
                next.push(f);
                continue;
            }
            let (fx2, fy2) = (f.x + f.length, f.y + f.width);
            let (ux2, uy2) = (used.x + used.length, used.y + used.width);
            if used.x > f.x + EPS {
                next.push(Rect {
                    length: used.x - f.x,
                    ..f
                });
            }
            if ux2 < fx2 - EPS {
                next.push(Rect {
                    x: ux2,
                    length: fx2 - ux2,
                    ..f
                });
            }
            if used.y > f.y + EPS {
                next.push(Rect {
                    width: used.y - f.y,
                    ..f
                });
            }
            if uy2 < fy2 - EPS {
                next.push(Rect {
                    y: uy2,
                    width: fy2 - uy2,
                    ..f
                });
            }
        }
        // Drop rectangles inside another.
        let mut kept: Vec<Rect> = Vec::new();
        for (i, a) in next.iter().enumerate() {
            let inside = next
                .iter()
                .enumerate()
                .any(|(j, b)| i != j && contains(b, a) && (!contains(a, b) || j < i));
            if !inside {
                kept.push(*a);
            }
        }
        self.free = kept;
    }

    /// The corner box round everything placed: (length, width).
    pub fn used(&self) -> (f64, f64) {
        self.placed
            .iter()
            .fold((0.0_f64, 0.0_f64), |(l, w), (_, r, _)| {
                (l.max(r.x + r.length), w.max(r.y + r.width))
            })
    }
}

fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.length - EPS
        && b.x < a.x + a.length - EPS
        && a.y < b.y + b.width - EPS
        && b.y < a.y + a.width - EPS
}

fn contains(outer: &Rect, inner: &Rect) -> bool {
    inner.x >= outer.x - EPS
        && inner.y >= outer.y - EPS
        && inner.x + inner.length <= outer.x + outer.length + EPS
        && inner.y + inner.width <= outer.y + outer.width + EPS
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

    #[test]
    fn fills_a_bin_with_no_overlaps() {
        let mut bin = Bin::new(800.0, 400.0);
        let mut n = 0;
        for k in 0..20 {
            if bin.insert(&item(k, 190.0, 95.0)) {
                n += 1;
            }
        }
        // 4 across by 4 down fit in 800 x 400.
        assert_eq!(n, 16);
        for (i, (_, a, _)) in bin.placed.iter().enumerate() {
            assert!(a.x + a.length <= 800.0 + EPS && a.y + a.width <= 400.0 + EPS);
            for (_, b, _) in &bin.placed[i + 1..] {
                assert!(!overlaps(a, b), "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn refuses_what_does_not_fit() {
        let mut bin = Bin::new(800.0, 400.0);
        assert!(!bin.insert(&item(0, 900.0, 100.0)));
        assert!(!bin.insert(&item(1, 100.0, 900.0)));
    }

    #[test]
    fn used_is_the_box_round_the_parts() {
        let mut bin = Bin::new(800.0, 400.0);
        assert_eq!(bin.used(), (0.0, 0.0));
        bin.insert(&item(0, 300.0, 100.0));
        bin.insert(&item(1, 300.0, 100.0));
        let (l, w) = bin.used();
        for (_, r, _) in &bin.placed {
            assert!(r.x + r.length <= l + EPS && r.y + r.width <= w + EPS);
        }
        assert!(
            bin.placed
                .iter()
                .any(|(_, r, _)| (r.x + r.length - l).abs() < EPS)
        );
        assert!(
            bin.placed
                .iter()
                .any(|(_, r, _)| (r.y + r.width - w).abs() < EPS)
        );
    }
}
