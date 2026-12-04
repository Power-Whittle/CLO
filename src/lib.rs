//! The Cut List Optimizer add-on's engine. PowerWhittle sends a [`Request`] (the cut list, the
//! stock, the settings and the machine's bed) and gets back a [`Plan`]: what is cut from each
//! sheet, on the table saw and on the CNC, in what order.

pub mod guillotine;
pub mod maxrects;
pub mod model;
pub mod orient;
pub mod outline;
pub mod plan;
pub mod route;
pub mod size;

pub use model::{Plan, Request};
pub use plan::optimize;

/// The version of the request and plan format, given in every plan. 2 added areas, 3 slab
/// outlines.
pub const FORMAT: u32 = 3;
