//! Which ways round a piece may lie on its stock, so its grain runs the way it asks.

use crate::model::{PieceGrain, StockGrain};

/// The turns allowed: `false` lays the piece's length along the stock's length, `true` turns it
/// a quarter. Always at least one.
pub fn turns(piece: PieceGrain, stock: StockGrain) -> &'static [bool] {
    match (piece, stock) {
        (PieceGrain::Either, _) | (_, StockGrain::None) => &[false, true],
        (PieceGrain::Length, StockGrain::Length) | (PieceGrain::Width, StockGrain::Width) => {
            &[false]
        }
        (PieceGrain::Length, StockGrain::Width) | (PieceGrain::Width, StockGrain::Length) => {
            &[true]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_along_the_piece_follows_the_stock() {
        assert_eq!(turns(PieceGrain::Length, StockGrain::Length), &[false]);
        assert_eq!(turns(PieceGrain::Length, StockGrain::Width), &[true]);
        assert_eq!(turns(PieceGrain::Width, StockGrain::Length), &[true]);
        assert_eq!(turns(PieceGrain::Width, StockGrain::Width), &[false]);
    }

    #[test]
    fn no_grain_either_way_turns_freely() {
        assert_eq!(
            turns(PieceGrain::Either, StockGrain::Length),
            &[false, true]
        );
        assert_eq!(turns(PieceGrain::Length, StockGrain::None), &[false, true]);
    }
}
