//! Measures and checks a real engine from outside, over the same connection as
//! the text service: `ohagey-tools <tool> [--option=value]`.
//!
//! `OHAGEY_ENGINE_PATH` says which engine. Each tool starts its own, on an empty
//! profile, so that nothing here is learnt into the one somebody types with.
//! The scripts in the directory above are the way in, and set up the rest.

mod context;
mod harness;
mod imported;
mod latency;
mod learning;
mod personalization;
mod roundtrip;
mod stability;
mod userdict;

use std::process::ExitCode;

use harness::{Options, Result};

type Tool = fn(Options) -> Result<()>;

const TOOLS: [(&str, Tool); 8] = [
    ("roundtrip", roundtrip::run),
    ("context", context::run),
    ("imported", imported::run),
    ("latency", latency::run),
    ("learning", learning::run),
    ("personalization", personalization::run),
    ("stability", stability::run),
    ("userdict", userdict::run),
];

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let name = arguments.next().unwrap_or_default();
    let Some((_, tool)) = TOOLS.iter().find(|(known, _)| *known == name) else {
        eprintln!("usage: ohagey-tools {} [--option=value]", TOOLS.map(|(known, _)| known).join("|"));
        return ExitCode::FAILURE;
    };
    match tool(Options::new(arguments)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            println!("\nFAILED: {error}");
            ExitCode::FAILURE
        }
    }
}
