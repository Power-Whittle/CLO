//! `powerwhittle-clo`: PowerWhittle runs it behind its Cut List Optimizer window. It is not
//! meant to be run by hand.
//!
//! ```text
//! powerwhittle-clo optimize   reads a request (JSON) on standard input, writes the plan (JSON)
//! powerwhittle-clo format     prints the request/plan format version
//! ```
//!
//! What went wrong goes to standard error, and the program ends with a failure.

use std::io::{Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["format"] => {
            println!("{}", powerwhittle_clo::FORMAT);
            ExitCode::SUCCESS
        }
        ["optimize"] => match optimize() {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!(
                "This is part of PowerWhittle's Cut List Optimizer add-on. Open it from \
                 PowerWhittle instead."
            );
            ExitCode::from(2)
        }
    }
}

fn optimize() -> Result<(), String> {
    let mut input = String::new();
    std::io::stdin()
        .read_to_string(&mut input)
        .map_err(|e| format!("could not read the cut list: {e}"))?;
    let request: powerwhittle_clo::Request =
        serde_json::from_str(&input).map_err(|e| format!("the cut list could not be read: {e}"))?;
    let plan = powerwhittle_clo::optimize(&request);
    let out = serde_json::to_string(&plan).map_err(|e| format!("could not write the plan: {e}"))?;
    std::io::stdout()
        .write_all(out.as_bytes())
        .map_err(|e| format!("could not write the plan: {e}"))
}
