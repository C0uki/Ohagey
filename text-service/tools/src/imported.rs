//! What does a text that the user hands over do to the conversions? (decision
//! 0037)
//!
//! It goes into the personal model, which decision 0034 found to be dangerous
//! when it is built wrong. So: it may not break unrelated conversions.
//!
//! With `--reading` and `--target` it also shows whether the text lifts that
//! candidate. Nothing is ever committed here, so if it moves, it was the text
//! and not the learning store.

use std::thread::sleep;
use std::time::Duration;

use crate::harness::{
    Checks, Options, Profile, Result, Started, broken, evaluate, evaluation, rank, right, top,
};

pub fn run(mut options: Options) -> Result<()> {
    let promotion = options.text("reading").zip(options.text("target"));
    let text = match options.text("text") {
        Some(path) => std::fs::read_to_string(path)?,
        // Written around one phrase, which is also the shape that did the most
        // damage: both are measured in one go.
        None if promotion.is_some() => include_str!("../imported-promotion-sample.txt").into(),
        None => include_str!("../corpus-sample.txt").into(),
    };
    // Learning from it takes about 8 seconds with the base model that ships.
    let settle = Duration::from_secs(options.number("settle-seconds", 30)?.into());
    options.done()?;
    let profile = Profile::new()?;
    let engine = Started::with_model(&profile)?;

    let before = evaluate(&engine, 5)?;
    for ((reading, expected), answer) in evaluation().iter().zip(&before).take(5) {
        println!("  {reading} -> {}   (expected {expected})", top(answer));
    }
    // If nothing was right, nothing can break: this once passed on 0 of 32.
    if right(&before) * 2 < before.len() {
        return Err(format!("only {} of {} are right to begin with", right(&before), before.len()).into());
    }
    let rank_of_target = || -> Result<Option<usize>> {
        let Some((reading, target)) = &promotion else { return Ok(None) };
        Ok(rank(&engine.convert(reading, 20, "")?, target))
    };
    let rank_before = rank_of_target()?;
    if promotion.is_some() && rank_before.is_none() {
        return Err("the target is not a candidate for that reading".into());
    }

    // All that the settings app does. The engine notices at the next conversion.
    profile.write(r"personal\imported.txt", &text)?;
    engine.convert("あ", 5, "")?;
    println!("\n  {} characters imported, waiting {} s", text.chars().count(), settle.as_secs());
    sleep(settle);

    let mut checks = Checks::default();
    checks.check(broken(&before, &evaluate(&engine, 5)?) == 0, "the text breaks no other conversion");
    if let Some(rank_before) = rank_before {
        let rank_after = rank_of_target()?;
        println!("  target: rank {rank_before} -> {rank_after:?}");
        checks.check(rank_after.is_some_and(|after| after < rank_before), "the text alone lifts the target");
    }
    checks.finish()
}
