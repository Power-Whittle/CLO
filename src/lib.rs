//! The Cut List Optimizer add-on's engine. PowerWhittle sends a [`Request`] (the cut list, the
//! stock, the settings and the machine's bed) and gets back a [`Plan`]: what is cut from each
//! sheet, on the table saw and on the CNC, in what order.

pub mod guillotine;
pub mod maxrects;
pub mod model;
pub mod orient;
pub mod plan;
pub mod route;
pub mod size;

pub use model::{Plan, Request};
pub use plan::optimize;

/// The version of the request and plan format. PowerWhittle checks it before sending.
pub const FORMAT: u32 = 1;
