# Cut List Optimizer (PowerWhittle add-on)

Plans how a cut list is cut from sheets and boards: which pieces are broken down on the table
saw, which go to the CNC on bed-sized blanks, in what order the saw cuts are made, and what is
left over. It respects grain direction, saw kerf, bit width, edge banding and your machine's bed,
and works around marked areas of a sheet: scrap (a knot or split, which cuts may pass through)
and keep (a figure to save, which comes off whole).

**Install it from PowerWhittle:** Gadgets ▸ Add-ons ▸ Cut List Optimizer ▸ Install. It is free,
official and signed by PowerWhittle. Everything you see is PowerWhittle's own Cut List Optimizer
window; this add-on is the engine behind it and does nothing on its own.

## For developers

`powerwhittle-clo optimize` reads a request (JSON) on standard input and writes the plan (JSON)
to standard output. Every length is in millimetres. The format is in `src/model.rs`;
`powerwhittle-clo format` prints its version, and every plan carries it as `format`.

Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`.
Releases: bump `version` in `addon.toml` and `Cargo.toml`, then push a `v*` tag or press Run workflow; the release workflow
builds Linux, Windows and Mac zips and PowerWhittle's Sign add-ons workflow signs them.

Licence: see LICENSE.
