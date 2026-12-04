//! Behaviour of a whole run, through `optimize` only.

use super::*;
use crate::model::{
    Area, AreaKind, AreaShape, Goal, Piece, PieceGrain, Preference, Settings, Stock,
};

const PLY: &str = "Birch ply";

fn sheet_4x8(count: u32) -> Stock {
    Stock {
        id: "ply".into(),
        material: PLY.into(),
        thickness: 19.0,
        length: 2440.0,
        width: 1220.0,
        count,
        grain: StockGrain::Length,
        areas: Vec::new(),
        outline: Vec::new(),
    }
}

fn piece(id: &str, qty: u32, length: f64, width: f64) -> Piece {
    Piece {
        id: id.into(),
        name: id.into(),
        qty,
        length,
        width,
        material: PLY.into(),
        thickness: 19.0,
        ..Piece::default()
    }
}

fn request(pieces: Vec<Piece>, stock: Vec<Stock>) -> Request {
    Request {
        pieces,
        stock,
        settings: Settings::default(),
        bed: Some(Size {
            length: 800.0,
            width: 400.0,
        }),
    }
}

/// Every placement lies on its sheet, and no two overlap.
fn check_sheets(plan: &Plan) {
    for sheet in &plan.sheets {
        let mut rects: Vec<Rect> = sheet.pieces.iter().map(|p| p.at).collect();
        rects.extend(sheet.blanks.iter().map(|b| b.at));
        for (i, a) in rects.iter().enumerate() {
            assert!(a.x >= -EPS && a.y >= -EPS, "{a:?} off the sheet");
            assert!(
                a.x + a.length <= sheet.size.length + EPS
                    && a.y + a.width <= sheet.size.width + EPS,
                "{a:?} off the sheet"
            );
            for b in &rects[i + 1..] {
                let apart = a.x + a.length <= b.x + EPS
                    || b.x + b.length <= a.x + EPS
                    || a.y + a.width <= b.y + EPS
                    || b.y + b.width <= a.y + EPS;
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
        for blank in &sheet.blanks {
            for part in &blank.parts {
                assert!(part.at.x + part.at.length <= blank.at.length + EPS);
                assert!(part.at.y + part.at.width <= blank.at.width + EPS);
            }
        }
    }
}

fn placed(plan: &Plan) -> usize {
    plan.sheets
        .iter()
        .map(|s| s.pieces.len() + s.blanks.iter().map(|b| b.parts.len()).sum::<usize>())
        .sum()
}

#[test]
fn a_bookcase_comes_out_of_one_sheet() {
    let mut bracket = piece("bracket", 2, 350.0, 180.0);
    bracket.shaped = true;
    let req = request(
        vec![
            piece("side", 2, 760.0, 600.0),
            piece("top", 1, 860.0, 600.0),
            piece("shelf", 2, 860.0, 300.0),
            bracket,
        ],
        vec![sheet_4x8(2)],
    );
    let plan = optimize(&req);
    check_sheets(&plan);
    assert!(plan.unplaced.is_empty(), "{:?}", plan.unplaced);
    assert_eq!(plan.sheets.len(), 1);
    assert_eq!(placed(&plan), 7);
    let blanks: Vec<&Blank> = plan.sheets.iter().flat_map(|s| &s.blanks).collect();
    assert_eq!(blanks.len(), 1, "both brackets share one blank");
    assert_eq!(blanks[0].label, "A");
    assert!(blanks[0].parts.iter().all(|p| p.route == Route::Cnc));
    assert!(plan.total_cuts > 0);
}

#[test]
fn a_piece_bigger_than_the_bed_is_left_out_under_cnc_only() {
    let mut req = request(vec![piece("big", 1, 1000.0, 1000.0)], vec![sheet_4x8(0)]);
    req.settings.preference = Preference::CncOnly;
    let plan = optimize(&req);
    assert_eq!(plan.unplaced.len(), 1);
    assert_eq!(plan.unplaced[0].reason, Reason::TooBigForBed);
    assert!(plan.sheets.is_empty());
}

#[test]
fn cnc_blanks_keep_the_clamp_margin_and_fit_the_bed() {
    let mut p = piece("crest", 1, 700.0, 150.0);
    p.shaped = true;
    let mut req = request(vec![p], vec![sheet_4x8(1)]);
    req.settings.clamp_margin = 12.0;
    let plan = optimize(&req);
    let blank = &plan.sheets[0].blanks[0];
    let part = &blank.parts[0];
    assert!((part.at.x - 12.0).abs() < EPS && (part.at.y - 12.0).abs() < EPS);
    assert!(blank.at.length.max(blank.at.width) <= 800.0 + EPS);
    assert!((blank.at.length.max(blank.at.width) - 724.0).abs() < EPS);
}

#[test]
fn grain_along_the_length_is_never_turned_on_a_length_grain_sheet() {
    let mut p = piece("door", 6, 700.0, 400.0);
    p.grain = PieceGrain::Length;
    let mut req = request(vec![p], vec![sheet_4x8(0)]);
    req.settings.preference = Preference::SawOnly;
    let plan = optimize(&req);
    check_sheets(&plan);
    assert!(plan.unplaced.is_empty());
    for sheet in &plan.sheets {
        for p in &sheet.pieces {
            assert!(!p.turned);
            assert!((p.at.length - 700.0).abs() < EPS);
        }
    }
}

#[test]
fn running_out_of_sheets_says_so() {
    let mut req = request(vec![piece("panel", 3, 2400.0, 1200.0)], vec![sheet_4x8(2)]);
    req.settings.preference = Preference::SawOnly;
    let plan = optimize(&req);
    assert_eq!(plan.sheets.len(), 2);
    assert_eq!(plan.unplaced.len(), 1);
    assert_eq!(plan.unplaced[0].reason, Reason::OutOfStock);
}

#[test]
fn a_piece_bigger_than_any_sheet_says_so() {
    let plan = optimize(&request(
        vec![piece("huge", 1, 3000.0, 1300.0)],
        vec![sheet_4x8(0)],
    ));
    assert_eq!(plan.unplaced[0].reason, Reason::TooBigForStock);
}

#[test]
fn a_piece_with_no_matching_stock_says_so() {
    let mut p = piece("oak", 1, 300.0, 200.0);
    p.material = "Oak".into();
    let plan = optimize(&request(vec![p], vec![sheet_4x8(0)]));
    assert_eq!(plan.unplaced[0].reason, Reason::NoStock);
}

#[test]
fn least_waste_picks_the_smaller_sheet() {
    let small = Stock {
        id: "half".into(),
        length: 1220.0,
        width: 610.0,
        ..sheet_4x8(0)
    };
    let mut req = request(vec![piece("a", 2, 500.0, 500.0)], vec![sheet_4x8(0), small]);
    req.settings.preference = Preference::SawOnly;
    let plan = optimize(&req);
    assert_eq!(plan.sheets.len(), 1);
    assert_eq!(plan.sheets[0].stock, "half");
}

#[test]
fn fewest_cuts_never_uses_more_cuts_than_least_waste() {
    let pieces = vec![
        piece("a", 4, 600.0, 300.0),
        piece("b", 3, 450.0, 250.0),
        piece("c", 2, 900.0, 400.0),
    ];
    let mut req = request(pieces, vec![sheet_4x8(0)]);
    req.settings.preference = Preference::SawOnly;
    let waste = optimize(&req);
    req.settings.optimize_for = vec![Goal::FewestCuts];
    let cuts = optimize(&req);
    check_sheets(&cuts);
    assert!(cuts.total_cuts <= waste.total_cuts);
    assert!(cuts.unplaced.is_empty());
}

#[test]
fn cut_order_is_numbered_from_one_on_each_sheet() {
    let mut req = request(vec![piece("a", 3, 600.0, 300.0)], vec![sheet_4x8(0)]);
    req.settings.preference = Preference::SawOnly;
    let plan = optimize(&req);
    let orders: Vec<u32> = plan.sheets[0].cuts.iter().map(|c| c.order).collect();
    assert_eq!(orders, (1..=orders.len() as u32).collect::<Vec<_>>());
}

#[test]
fn waste_and_offcuts_account_for_the_sheet() {
    let mut req = request(vec![piece("a", 1, 1220.0, 610.0)], vec![sheet_4x8(0)]);
    req.settings.preference = Preference::SawOnly;
    req.settings.saw_kerf = 0.0;
    let plan = optimize(&req);
    let sheet = &plan.sheets[0];
    assert!(!sheet.offcuts.is_empty());
    assert!(
        sheet.waste < 0.01,
        "a clean quarter leaves big offcuts: {}",
        sheet.waste
    );
}

#[test]
fn blank_letters_run_past_z() {
    assert_eq!(letters(0), "A");
    assert_eq!(letters(25), "Z");
    assert_eq!(letters(26), "AA");
    assert_eq!(letters(27), "AB");
}

#[test]
fn a_request_with_only_some_fields_still_reads() {
    let req: Request = serde_json::from_str(
        r#"{"pieces":[{"id":"a","length":300,"width":200}],
            "stock":[{"id":"s","length":2440,"width":1220}]}"#,
    )
    .unwrap();
    let plan = optimize(&req);
    assert!(plan.unplaced.is_empty());
    assert_eq!(placed(&plan), 1);
    assert!(plan.notes.is_empty());
}

#[test]
fn under_either_a_small_rectangle_rides_on_a_blank_with_room() {
    let mut crest = piece("crest", 1, 700.0, 200.0);
    crest.shaped = true;
    let req = request(
        vec![crest, piece("cleat", 1, 300.0, 100.0)],
        vec![sheet_4x8(0)],
    );
    let plan = optimize(&req);
    check_sheets(&plan);
    let blank = &plan.sheets[0].blanks[0];
    let on_blank: Vec<&str> = blank.parts.iter().map(|p| p.piece.as_str()).collect();
    assert_eq!(on_blank, ["crest", "cleat"]);
    assert!(plan.sheets[0].pieces.is_empty());
}

#[test]
fn prefer_saw_keeps_that_rectangle_on_the_saw() {
    let mut crest = piece("crest", 1, 700.0, 200.0);
    crest.shaped = true;
    let mut req = request(
        vec![crest, piece("cleat", 1, 300.0, 100.0)],
        vec![sheet_4x8(0)],
    );
    req.settings.preference = Preference::PreferSaw;
    let plan = optimize(&req);
    assert_eq!(plan.sheets[0].pieces.len(), 1);
    assert_eq!(plan.sheets[0].pieces[0].piece, "cleat");
}

/// A 100 mm knot (or figure) in the middle of a 4 × 8 sheet, of `kind`.
fn sheet_with(kind: AreaKind) -> Stock {
    Stock {
        areas: vec![Area {
            kind,
            shape: AreaShape::Ellipse,
            x: 1220.0,
            y: 610.0,
            length: 100.0,
            width: 60.0,
            angle: 30.0,
        }],
        ..sheet_4x8(1)
    }
}

/// Twelve 600 × 280 shelves: enough to want the middle of the sheet.
fn shelves(stock: Stock) -> Plan {
    let mut req = request(vec![piece("shelf", 12, 600.0, 280.0)], vec![stock]);
    req.settings.preference = Preference::SawOnly;
    optimize(&req)
}

fn crosses(cut: &Cut, r: &Rect) -> bool {
    let (lo_x, hi_x) = (cut.x1.min(cut.x2), cut.x1.max(cut.x2));
    let (lo_y, hi_y) = (cut.y1.min(cut.y2), cut.y1.max(cut.y2));
    lo_x < r.x + r.length - EPS
        && hi_x > r.x + EPS
        && lo_y < r.y + r.width - EPS
        && hi_y > r.y + EPS
}

#[test]
fn no_piece_covers_a_scrap_area_but_cuts_may_cross_it() {
    let stock = sheet_with(AreaKind::Scrap);
    let zone = stock.areas[0].bounds(Settings::default().area_margin);
    let plan = shelves(stock);
    check_sheets(&plan);
    assert_eq!(plan.format, crate::FORMAT);
    assert!(placed(&plan) >= 10, "most still fit: {}", placed(&plan));
    for p in &plan.sheets[0].pieces {
        assert!(
            !crate::guillotine::overlaps(&p.at, &zone),
            "{:?} covers the knot",
            p.at
        );
    }
    assert!(plan.sheets[0].kept.is_empty());
}

#[test]
fn a_keep_area_comes_off_whole_with_no_piece_or_cut_on_it() {
    let stock = sheet_with(AreaKind::Keep);
    let zone = stock.areas[0].bounds(Settings::default().area_margin);
    let plan = shelves(stock);
    check_sheets(&plan);
    let sheet = &plan.sheets[0];
    assert_eq!(sheet.kept.len(), 1);
    let k = sheet.kept[0];
    assert!(
        (k.x - zone.x).abs() < 1e-6 && (k.length - zone.length).abs() < 1e-6,
        "{k:?}"
    );
    for p in &sheet.pieces {
        assert!(!crate::guillotine::overlaps(&p.at, &zone));
    }
    for c in &sheet.cuts {
        assert!(
            !crosses(c, &zone),
            "cut {} runs across the keep area",
            c.order
        );
    }
    // the cuts that free it come first, so it comes off before the pieces round it
    assert!(sheet.cuts.len() >= 4);
}

#[test]
fn a_blank_never_sits_on_an_area_either() {
    let stock = sheet_with(AreaKind::Scrap);
    let zone = stock.areas[0].bounds(Settings::default().area_margin);
    let mut req = request(vec![piece("panel", 6, 700.0, 350.0)], vec![stock]);
    req.settings.preference = Preference::CncOnly;
    let plan = optimize(&req);
    check_sheets(&plan);
    assert!(!plan.sheets[0].blanks.is_empty());
    for b in &plan.sheets[0].blanks {
        assert!(!crate::guillotine::overlaps(&b.at, &zone));
    }
}

#[test]
fn a_turned_area_takes_the_box_round_it() {
    let rect = Area {
        shape: AreaShape::Rectangle,
        x: 100.0,
        y: 100.0,
        length: 40.0,
        width: 20.0,
        angle: 90.0,
        ..Area::default()
    };
    let b = rect.bounds(0.0);
    assert!(
        (b.length - 20.0).abs() < 1e-9 && (b.width - 40.0).abs() < 1e-9,
        "{b:?}"
    );
    let circle = Area {
        shape: AreaShape::Ellipse,
        length: 50.0,
        width: 50.0,
        angle: 37.0,
        ..rect
    };
    let b = circle.bounds(5.0);
    assert!(
        (b.length - 60.0).abs() < 1e-9 && (b.x - 70.0).abs() < 1e-9,
        "{b:?}"
    );
}

#[test]
fn a_blank_turned_on_its_sheet_turns_its_parts_with_it() {
    // a long narrow sheet: the bed-sized blank only fits turned
    let narrow = Stock {
        length: 2440.0,
        width: 600.0,
        grain: StockGrain::None,
        ..sheet_4x8(1)
    };
    let mut req = request(vec![piece("foot", 1, 300.0, 100.0)], vec![narrow]);
    req.bed = Some(Size {
        length: 400.0,
        width: 800.0,
    });
    req.settings.preference = Preference::CncOnly;
    let plan = optimize(&req);
    check_sheets(&plan);
    assert_eq!(placed(&plan), 1);
}

#[test]
fn stock_with_no_thickness_or_material_takes_any_piece() {
    let any = Stock {
        material: String::new(),
        thickness: 0.0,
        ..sheet_4x8(1)
    };
    let plan = optimize(&request(vec![piece("shelf", 2, 600.0, 300.0)], vec![any]));
    assert_eq!(placed(&plan), 2);
    assert!(plan.unplaced.is_empty());
    // a stock of another thickness still refuses it
    let thin = Stock {
        thickness: 6.0,
        ..sheet_4x8(1)
    };
    let plan = optimize(&request(vec![piece("shelf", 1, 600.0, 300.0)], vec![thin]));
    assert_eq!(placed(&plan), 0);
}

/// A live-edge slab about 43 × 26 in, narrowing to 18 in at one end.
fn slab() -> Stock {
    Stock {
        id: "slab".into(),
        material: PLY.into(),
        thickness: 19.0,
        length: 1100.0,
        width: 660.0,
        count: 1,
        grain: StockGrain::Length,
        areas: Vec::new(),
        outline: vec![[0.0, 100.0], [1100.0, 0.0], [1100.0, 660.0], [0.0, 560.0]],
    }
}

#[test]
fn pieces_on_a_slab_stay_inside_its_edge() {
    let outline = crate::outline::Outline::new(&slab().outline).unwrap();
    let mut req = request(vec![piece("board", 3, 900.0, 120.0)], vec![slab()]);
    req.settings.preference = Preference::SawOnly;
    let plan = optimize(&req);
    assert_eq!(placed(&plan), 3, "{plan:#?}");
    for s in &plan.sheets {
        for p in &s.pieces {
            assert!(outline.holds(&p.at), "{:?} is off the slab", p.at);
        }
        for o in &s.offcuts {
            assert!(outline.holds(o), "offcut {o:?} is off the slab");
        }
    }
    // a piece longer than the slab is wide at its narrow end still fits along it, but one
    // that only fits in the bounding box does not
    let req = request(vec![piece("wide", 1, 1050.0, 620.0)], vec![slab()]);
    assert_eq!(placed(&optimize(&req)), 0);
}
