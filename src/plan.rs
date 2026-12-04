//! The whole run: route each copy, nest the CNC parts onto bed-sized blanks, then break the
//! stock down on the saw, trying several ways and keeping the one that best meets the goals.

use crate::guillotine::{EPS, Fit, Item, SheetPack, Split};
use crate::maxrects::Bin;
use crate::model::{
    AreaKind, Blank, Cut, Goal, Placement, Plan, Reason, Rect, Request, Route, Sheet, Size,
    StockGrain, Unplaced,
};
use crate::orient::turns;
use crate::route::{Way, decide, usable_bed};
use crate::size::cut_size;

/// One copy of one piece.
#[derive(Clone, Copy, Debug)]
struct Copy {
    piece: usize,
    copy: u32,
}

/// Copies that share the same stock (material and thickness).
struct Group {
    stocks: Vec<usize>,
    grain: StockGrain,
    saw: Vec<Copy>,
    cnc: Vec<Copy>,
    flex: Vec<Copy>,
}

/// Plans the cut list in `req`.
pub fn optimize(req: &Request) -> Plan {
    let mut plan = Plan {
        format: crate::FORMAT,
        ..Plan::default()
    };
    let bed = usable_bed(req.bed, &req.settings);
    let mut groups: Vec<Group> = Vec::new();
    for (pi, piece) in req.pieces.iter().enumerate() {
        let stocks = candidates(req, pi);
        for copy in 1..=piece.qty {
            let c = Copy { piece: pi, copy };
            let Some(&first) = stocks.first() else {
                unplace(&mut plan, req, c, Reason::NoStock);
                continue;
            };
            let grain = req.stock[first].grain;
            let way = decide(piece, &req.settings, bed, grain, &mut plan.notes);
            let g = group_of(&mut groups, &stocks, grain);
            match way {
                Way::Saw => g.saw.push(c),
                Way::Cnc => g.cnc.push(c),
                Way::Flex => g.flex.push(c),
                Way::Not(reason) => unplace(&mut plan, req, c, reason),
            }
        }
    }
    for g in &groups {
        pack_group(req, g, bed, &mut plan);
    }
    label_blanks(&mut plan);
    plan.total_cuts = plan.sheets.iter().map(|s| s.cuts.len() as u32).sum();
    plan
}

/// The stock a piece can come from: same material (ignoring case) and thickness. A blank
/// material or a thickness of 0, on the piece or on the stock, matches any.
fn candidates(req: &Request, piece: usize) -> Vec<usize> {
    let p = &req.pieces[piece];
    let material = p.material.trim().to_lowercase();
    req.stock
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            let theirs = s.material.trim().to_lowercase();
            (material.is_empty() || theirs.is_empty() || theirs == material)
                && (p.thickness <= EPS
                    || s.thickness <= EPS
                    || (s.thickness - p.thickness).abs() < 0.01)
                && s.length > EPS
                && s.width > EPS
        })
        .map(|(i, _)| i)
        .collect()
}

fn group_of<'a>(groups: &'a mut Vec<Group>, stocks: &[usize], grain: StockGrain) -> &'a mut Group {
    let at = match groups.iter().position(|g| g.stocks == stocks) {
        Some(at) => at,
        None => {
            groups.push(Group {
                stocks: stocks.to_vec(),
                grain,
                saw: Vec::new(),
                cnc: Vec::new(),
                flex: Vec::new(),
            });
            groups.len() - 1
        }
    };
    &mut groups[at]
}

fn unplace(plan: &mut Plan, req: &Request, c: Copy, reason: Reason) {
    plan.unplaced.push(Unplaced {
        piece: req.pieces[c.piece].id.clone(),
        copy: c.copy,
        reason,
    });
}

/// A copy with the size it is cut at.
#[derive(Clone, Copy)]
struct Sized {
    c: Copy,
    size: Size,
}

fn sized(req: &Request, plan: &mut Plan, copies: &[Copy], route: Route) -> Vec<Sized> {
    let mut out = Vec::new();
    for &c in copies {
        match cut_size(&req.pieces[c.piece], &req.settings, route) {
            Some(size) => out.push(Sized { c, size }),
            None => unplace(plan, req, c, Reason::NoSize),
        }
    }
    out.sort_by(|a, b| area(b.size).total_cmp(&area(a.size)));
    out
}

fn area(s: Size) -> f64 {
    s.length * s.width
}

fn pack_group(req: &Request, g: &Group, bed: Option<Size>, plan: &mut Plan) {
    let s = &req.settings;
    let cnc = sized(req, plan, &g.cnc, Route::Cnc);
    let flex = sized(req, plan, &g.flex, Route::Cnc);
    let gap = s.bit_diameter.max(0.0);
    let mut bins: Vec<(Bin, Vec<Sized>)> = Vec::new();
    let item = |i: usize, z: &Sized| Item {
        key: i,
        length: z.size.length + gap,
        width: z.size.width + gap,
        turns: turns(req.pieces[z.c.piece].grain, g.grain).to_vec(),
    };
    if let Some(bed) = bed {
        for z in &cnc {
            let placed = bins.iter_mut().any(|(bin, parts)| {
                let ok = bin.insert(&item(parts.len(), z));
                if ok {
                    parts.push(*z);
                }
                ok
            });
            if !placed {
                let mut bin = Bin::new(bed.length + gap, bed.width + gap);
                bin.insert(&item(0, z));
                bins.push((bin, vec![*z]));
            }
        }
    }
    // Under Either, a rectangle rides on a blank when there is room, else goes to the saw.
    let mut saw_copies = g.saw.clone();
    for z in &flex {
        let placed = bins.iter_mut().any(|(bin, parts)| {
            let ok = bin.insert(&item(parts.len(), z));
            if ok {
                parts.push(*z);
            }
            ok
        });
        if !placed {
            saw_copies.push(z.c);
        }
    }
    let saw = sized(req, plan, &saw_copies, Route::Saw);
    let blanks: Vec<Draft> = bins
        .iter()
        .map(|(bin, parts)| draft(req, g, bin, parts))
        .collect();
    saw_stage(req, g, &saw, &blanks, plan);
}

/// A blank before it has a place on a sheet.
struct Draft {
    size: Size,
    turns: Vec<bool>,
    parts: Vec<Placement>,
}

fn draft(req: &Request, g: &Group, bin: &Bin, parts: &[Sized]) -> Draft {
    let s = &req.settings;
    let gap = s.bit_diameter.max(0.0);
    let m = s.clamp_margin.max(0.0);
    let (l, w) = bin.used();
    let placed = bin
        .placed
        .iter()
        .map(|&(i, at, turned)| {
            let z = parts[i];
            Placement {
                piece: req.pieces[z.c.piece].id.clone(),
                copy: z.c.copy,
                at: Rect {
                    x: at.x + m,
                    y: at.y + m,
                    length: at.length - gap,
                    width: at.width - gap,
                },
                turned,
                cut: z.size,
                route: Route::Cnc,
            }
        })
        .collect();
    // A blank may lie either way on the sheet only when no part's grain cares.
    let free = g.grain == StockGrain::None
        || parts
            .iter()
            .all(|z| req.pieces[z.c.piece].grain == crate::model::PieceGrain::Either);
    Draft {
        size: Size {
            length: l - gap + 2.0 * m,
            width: w - gap + 2.0 * m,
        },
        turns: if free { vec![false, true] } else { vec![false] },
        parts: placed,
    }
}

/// One way of breaking the stock down.
struct Breakdown {
    sheets: Vec<(usize, SheetPack)>,
    unplaced: Vec<(usize, Reason)>,
}

fn saw_stage(req: &Request, g: &Group, saw: &[Sized], blanks: &[Draft], plan: &mut Plan) {
    let mut items: Vec<Item> = saw
        .iter()
        .enumerate()
        .map(|(i, z)| Item {
            key: i,
            length: z.size.length,
            width: z.size.width,
            turns: turns(req.pieces[z.c.piece].grain, g.grain).to_vec(),
        })
        .collect();
    items.extend(blanks.iter().enumerate().map(|(i, b)| Item {
        key: saw.len() + i,
        length: b.size.length,
        width: b.size.width,
        turns: b.turns.clone(),
    }));
    if items.is_empty() {
        return;
    }
    let best = best_breakdown(req, g, &items);
    for (key, reason) in best.unplaced {
        if key < saw.len() {
            unplace(plan, req, saw[key].c, reason);
        } else {
            for p in &blanks[key - saw.len()].parts {
                plan.unplaced.push(Unplaced {
                    piece: p.piece.clone(),
                    copy: p.copy,
                    reason,
                });
            }
        }
    }
    for (stock, pack) in best.sheets {
        let sheet = emit(req, stock, &pack, saw, blanks, plan);
        plan.sheets.push(sheet);
    }
}

fn best_breakdown(req: &Request, g: &Group, items: &[Item]) -> Breakdown {
    let mut best: Option<(Vec<f64>, Breakdown)> = None;
    for order in orders(items) {
        for fit in [Fit::BestArea, Fit::BestShortSide] {
            for split in [Split::MaxArea, Split::ShorterAxis, Split::Rip, Split::Cross] {
                for largest_first in [false, true] {
                    let stocks = stock_order(req, &g.stocks, largest_first);
                    let b = break_down(req, items, &order, fit, split, &stocks);
                    let score = score(req, &b);
                    if best.as_ref().is_none_or(|(s, _)| lexi_less(&score, s)) {
                        best = Some((score, b));
                    }
                }
            }
        }
    }
    best.map(|(_, b)| b).expect("at least one way is tried")
}

/// How items are ranked for one order: the bigger key goes first.
type SortKey = fn(&Item) -> (f64, f64);

/// Item orders to try: biggest area, longest side, widest, longest.
fn orders(items: &[Item]) -> Vec<Vec<usize>> {
    let keys: [SortKey; 4] = [
        |i| (i.length * i.width, i.length.max(i.width)),
        |i| (i.length.max(i.width), i.length.min(i.width)),
        |i| (i.width, i.length),
        |i| (i.length, i.width),
    ];
    keys.iter()
        .map(|key| {
            let mut order: Vec<usize> = (0..items.len()).collect();
            order.sort_by(|&a, &b| {
                let (ka, kb) = (key(&items[a]), key(&items[b]));
                kb.0.total_cmp(&ka.0).then(kb.1.total_cmp(&ka.1))
            });
            order
        })
        .collect()
}

fn stock_order(req: &Request, stocks: &[usize], largest_first: bool) -> Vec<usize> {
    let mut order = stocks.to_vec();
    order.sort_by(|&a, &b| {
        let (sa, sb) = (&req.stock[a], &req.stock[b]);
        let c = (sa.length * sa.width).total_cmp(&(sb.length * sb.width));
        if largest_first { c.reverse() } else { c }
    });
    order
}

fn usable(req: &Request, stock: usize) -> Rect {
    let s = &req.stock[stock];
    let t = req.settings.edge_trim.max(0.0);
    Rect {
        x: t,
        y: t,
        length: s.length - 2.0 * t,
        width: s.width - 2.0 * t,
    }
}

/// A new sheet of stock `stock`, its areas (with their margins) ready to work around.
fn fresh(req: &Request, stock: usize, kerf: f64) -> SheetPack {
    let margin = req.settings.area_margin.max(0.0);
    let (mut keep, mut scrap) = (Vec::new(), Vec::new());
    for a in &req.stock[stock].areas {
        let r = a.bounds(margin);
        match a.kind {
            AreaKind::Keep => keep.push(r),
            AreaKind::Scrap => scrap.push(r),
        }
    }
    let outline = crate::outline::Outline::new(&req.stock[stock].outline);
    SheetPack::with_areas(usable(req, stock), kerf, &keep, &scrap).inside(outline)
}

fn break_down(
    req: &Request,
    items: &[Item],
    order: &[usize],
    fit: Fit,
    split: Split,
    stocks: &[usize],
) -> Breakdown {
    let kerf = req.settings.saw_kerf.max(0.0);
    let mut b = Breakdown {
        sheets: Vec::new(),
        unplaced: Vec::new(),
    };
    for &i in order {
        let item = &items[i];
        let found = b
            .sheets
            .iter()
            .enumerate()
            .filter_map(|(si, (_, p))| p.choose(item, fit).map(|c| (si, c)))
            .min_by(|a, c| a.1.score.total_cmp(&c.1.score));
        if let Some((si, choice)) = found {
            b.sheets[si].1.place(item, choice, split);
            continue;
        }
        let opened = stocks.iter().find_map(|&st| {
            let count = req.stock[st].count;
            let used = b.sheets.iter().filter(|(s, _)| *s == st).count() as u32;
            if count > 0 && used >= count {
                return None;
            }
            let pack = fresh(req, st, kerf);
            pack.choose(item, fit).map(|c| (st, pack, c))
        });
        match opened {
            Some((st, mut pack, choice)) => {
                pack.place(item, choice, split);
                b.sheets.push((st, pack));
            }
            None => {
                let fits_some = stocks
                    .iter()
                    .any(|&st| fresh(req, st, kerf).choose(item, fit).is_some());
                let reason = if fits_some {
                    Reason::OutOfStock
                } else {
                    Reason::TooBigForStock
                };
                b.unplaced.push((item.key, reason));
            }
        }
    }
    b
}

/// Lower is better, compared in order: nothing left out first, then the goals as ticked, then
/// the rest as tie-breakers.
fn score(req: &Request, b: &Breakdown) -> Vec<f64> {
    let sheets = b.sheets.len() as f64;
    let area: f64 = b
        .sheets
        .iter()
        .map(|(s, _)| req.stock[*s].length * req.stock[*s].width)
        .sum();
    let cuts = b.sheets.iter().map(|(_, p)| p.cuts.len()).sum::<usize>() as f64;
    // Least waste: stock used, and on it, the leftover least broken up.
    let scattered = b.sheets.iter().map(|(_, p)| p.free.len()).sum::<usize>() as f64;
    let mut out = vec![b.unplaced.len() as f64];
    let goals = if req.settings.optimize_for.is_empty() {
        vec![Goal::LeastWaste]
    } else {
        req.settings.optimize_for.clone()
    };
    for goal in goals
        .iter()
        .chain(&[Goal::LeastWaste, Goal::FewestSheets, Goal::FewestCuts])
    {
        match goal {
            Goal::LeastWaste => out.extend([area, scattered]),
            Goal::FewestSheets => out.push(sheets),
            Goal::FewestCuts => out.push(cuts),
        }
    }
    out
}

fn lexi_less(a: &[f64], b: &[f64]) -> bool {
    for (x, y) in a.iter().zip(b) {
        if x < &(y - EPS) {
            return true;
        }
        if x > &(y + EPS) {
            return false;
        }
    }
    false
}

fn emit(
    req: &Request,
    stock: usize,
    pack: &SheetPack,
    saw: &[Sized],
    blanks: &[Draft],
    plan: &Plan,
) -> Sheet {
    let st = &req.stock[stock];
    let number = plan.sheets.iter().filter(|s| s.stock == st.id).count() as u32 + 1;
    let mut sheet = Sheet {
        stock: st.id.clone(),
        number,
        size: Size {
            length: st.length,
            width: st.width,
        },
        grain: st.grain,
        pieces: Vec::new(),
        blanks: Vec::new(),
        cuts: pack
            .cuts
            .iter()
            .enumerate()
            .map(|(i, c)| Cut {
                order: i as u32 + 1,
                x1: c.x1,
                y1: c.y1,
                x2: c.x2,
                y2: c.y2,
            })
            .collect(),
        offcuts: Vec::new(),
        kept: pack.kept.clone(),
        waste: 0.0,
    };
    let mut used = 0.0;
    for &(key, at, turned) in &pack.placed {
        used += at.length * at.width;
        if key < saw.len() {
            let z = saw[key];
            sheet.pieces.push(Placement {
                piece: req.pieces[z.c.piece].id.clone(),
                copy: z.c.copy,
                at,
                turned,
                cut: z.size,
                route: Route::Saw,
            });
        } else {
            let draft = &blanks[key - saw.len()];
            sheet.blanks.push(Blank {
                label: String::new(),
                at,
                parts: if turned {
                    turned_parts(&draft.parts, draft.size)
                } else {
                    draft.parts.clone()
                },
            });
        }
    }
    // what is kept whole is not scrap
    used += pack.kept.iter().map(|k| k.length * k.width).sum::<f64>();
    let min = req.settings.min_offcut.max(0.0);
    // on a slab, a leftover counts only where it is all slab
    let outline = crate::outline::Outline::new(&st.outline);
    for f in &pack.free {
        if f.length >= min - EPS
            && f.width >= min - EPS
            && outline.as_ref().is_none_or(|o| o.holds(f))
        {
            used += f.length * f.width;
            sheet.offcuts.push(*f);
        }
    }
    let whole = outline.map_or(st.length * st.width, |o| o.area());
    sheet.waste = if whole > EPS {
        (1.0 - used / whole).max(0.0)
    } else {
        0.0
    };
    sheet
}

/// A blank's parts once it is turned a quarter on its sheet: what ran along its length now
/// runs along its width.
fn turned_parts(parts: &[Placement], size: Size) -> Vec<Placement> {
    parts
        .iter()
        .map(|p| Placement {
            at: Rect {
                x: size.width - (p.at.y + p.at.width),
                y: p.at.x,
                length: p.at.width,
                width: p.at.length,
            },
            turned: !p.turned,
            ..p.clone()
        })
        .collect()
}

/// Names blanks A, B, ... Z, AA, AB, ... in sheet order.
fn label_blanks(plan: &mut Plan) {
    let mut n = 0;
    for sheet in &mut plan.sheets {
        for blank in &mut sheet.blanks {
            blank.label = letters(n);
            n += 1;
        }
    }
}

fn letters(mut n: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (n % 26) as u8);
        if n < 26 {
            break;
        }
        n = n / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).expect("ASCII letters")
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
