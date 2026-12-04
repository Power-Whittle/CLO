//! A slab's outline: the board's real edge, traced from a photo, in sheet millimetres. Nothing
//! may be placed outside it; saw cuts may run through what is outside, as through scrap.

use crate::model::Rect;

const EPS: f64 = 1e-9;

/// A closed outline, its points in order (either way round).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outline {
    points: Vec<[f64; 2]>,
}

impl Outline {
    /// The outline through `points`; `None` with fewer than three.
    pub fn new(points: &[[f64; 2]]) -> Option<Self> {
        (points.len() >= 3).then(|| Self {
            points: points.to_vec(),
        })
    }

    /// The area inside it, mm².
    pub fn area(&self) -> f64 {
        self.edges()
            .map(|([x1, y1], [x2, y2])| x1 * y2 - x2 * y1)
            .sum::<f64>()
            .abs()
            / 2.0
    }

    fn edges(&self) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
        let n = self.points.len();
        (0..n).map(move |i| (self.points[i], self.points[(i + 1) % n]))
    }

    /// Whether the point is inside (or on) the outline.
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let mut inside = false;
        for ([x1, y1], [x2, y2]) in self.edges() {
            if on_segment(x, y, [x1, y1], [x2, y2]) {
                return true;
            }
            if (y1 > y) != (y2 > y) {
                let cross = x1 + (y - y1) / (y2 - y1) * (x2 - x1);
                if x < cross {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Whether all of `r` is inside the outline: its corners are, and no edge of the outline
    /// cuts into it.
    pub fn holds(&self, r: &Rect) -> bool {
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.length, r.y + r.width);
        if ![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .iter()
            .all(|&(x, y)| self.contains(x, y))
        {
            return false;
        }
        // an outline point strictly inside the rectangle means an edge dips into it
        !self
            .points
            .iter()
            .any(|&[px, py]| px > x0 + EPS && px < x1 - EPS && py > y0 + EPS && py < y1 - EPS)
            && !self
                .edges()
                .any(|(a, b)| crosses_inside(a, b, x0, y0, x1, y1))
    }
}

fn on_segment(x: f64, y: f64, [x1, y1]: [f64; 2], [x2, y2]: [f64; 2]) -> bool {
    let cross = (x2 - x1) * (y - y1) - (y2 - y1) * (x - x1);
    let len = (x2 - x1).hypot(y2 - y1);
    cross.abs() <= 1e-6 * len.max(1.0)
        && x >= x1.min(x2) - 1e-6
        && x <= x1.max(x2) + 1e-6
        && y >= y1.min(y2) - 1e-6
        && y <= y1.max(y2) + 1e-6
}

/// Whether the segment passes through the open inside of the rectangle (an edge cutting a
/// corner off it, with both its ends outside).
fn crosses_inside(a: [f64; 2], b: [f64; 2], x0: f64, y0: f64, x1: f64, y1: f64) -> bool {
    // clip the segment to the rectangle (Liang-Barsky) and see whether any of it is inside
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (p, q) in [
        (-dx, a[0] - x0),
        (dx, x1 - a[0]),
        (-dy, a[1] - y0),
        (dy, y1 - a[1]),
    ] {
        if p.abs() < EPS {
            if q <= EPS {
                return false;
            }
        } else {
            let t = q / p;
            if p < 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
        }
    }
    if t1 - t0 <= EPS {
        return false;
    }
    let mid = (t0 + t1) / 2.0;
    let (mx, my) = (a[0] + dx * mid, a[1] + dy * mid);
    mx > x0 + EPS && mx < x1 - EPS && my > y0 + EPS && my < y1 - EPS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, length: f64, width: f64) -> Rect {
        Rect {
            x,
            y,
            length,
            width,
        }
    }

    /// A slab narrower at one end: 1000 long, 600 wide at x = 0, 400 wide at x = 1000.
    fn slab() -> Outline {
        Outline::new(&[[0.0, 0.0], [1000.0, 100.0], [1000.0, 500.0], [0.0, 600.0]]).unwrap()
    }

    #[test]
    fn a_rectangle_well_inside_is_held() {
        assert!(slab().holds(&rect(100.0, 150.0, 500.0, 300.0)));
    }

    #[test]
    fn a_rectangle_over_the_slanted_edge_is_not() {
        // its bottom right corner is below the edge from (0, 0) to (1000, 100)
        assert!(!slab().holds(&rect(500.0, 20.0, 400.0, 200.0)));
    }

    #[test]
    fn a_notch_cutting_into_a_rectangle_is_seen() {
        // every corner inside, but a V cut into the top edge dips into it
        let notched = Outline::new(&[
            [0.0, 0.0],
            [1000.0, 0.0],
            [1000.0, 600.0],
            [550.0, 600.0],
            [500.0, 300.0],
            [450.0, 600.0],
            [0.0, 600.0],
        ])
        .unwrap();
        assert!(!notched.holds(&rect(100.0, 100.0, 800.0, 400.0)));
        assert!(notched.holds(&rect(100.0, 100.0, 800.0, 150.0)));
    }

    #[test]
    fn fewer_than_three_points_is_no_outline() {
        assert!(Outline::new(&[[0.0, 0.0], [1.0, 1.0]]).is_none());
    }
}
