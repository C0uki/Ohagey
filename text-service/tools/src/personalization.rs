//! Does choosing a candidate lift it above what Zenzai prefers? (decision 0034)
//!
//! The learning store sits below the model and mostly does not show. The personal
//! model is mixed into it. That the chosen candidate rises is checked; what it
//! costs the others is reported, which sweep-personalization-alpha.ps1 reads.

use std::thread::sleep;
use std::time::Duration;

use ohagey_core::protocol::Conversion;

use crate::harness::{
    Checks, Options, Profile, Result, Started, broken, evaluate, print_ranking, rank, texts,
};

const COMMITS: u32 = 40;

/// What to choose: not the first, and a conversion of all that was typed.
///
/// The engine also offers conversions of only the beginning, and choosing one of
/// those teaches it nonsense. What was typed, unchanged, would rise whatever
/// personalisation does.
///
/// The first character of a candidate is never personalised, so one that differs
/// from the top there cannot pass it. If there is no other, `false`.
fn target<'a>(conversion: &'a Conversion, reading: &str) -> Option<(&'a str, bool)> {
    let top = conversion.candidates.first()?;
    let whole = || {
        let others = conversion.candidates.iter().skip(1);
        others.filter(|candidate| candidate.reading == reading && candidate.text != reading)
    };
    let within_reach = whole().find(|candidate| candidate.text.chars().next() == top.text.chars().next());
    within_reach
        .map(|candidate| (&*candidate.text, true))
        .or_else(|| Some((&*whole().next_back()?.text, false)))
}

pub fn run(mut options: Options) -> Result<()> {
    let reading = options.text("reading").unwrap_or_else(|| "ふくをきる".into());
    // Not only how many are shown: it steers the search itself.
    let n_best = options.number("n-best", 20)?;
    // A model that has seen one phrase forty times and nothing else pulls
    // everything towards it, and nobody's profile looks like that.
    let seed = options.text("seed-corpus");
    options.done()?;
    let profile = Profile::new()?;
    if let Some(seed) = seed {
        profile.write(r"personal\corpus.txt", &std::fs::read_to_string(seed)?)?;
    }
    let engine = Started::with_model(&profile)?;
    let mut checks = Checks::default();

    let unrelated = evaluate(&engine, n_best)?;
    // Last before the commits. The engine only learns what it remembers having
    // offered, and that is a handful of readings.
    let before = engine.convert(&reading, n_best, "")?;
    print_ranking("before", &before);
    let (target, within_reach) =
        target(&before, &reading).ok_or("no other conversion of the whole reading")?;
    let rank_before = rank(&before, target).ok_or("the target has no rank")?;
    println!("  target: {target}");
    if !within_reach {
        println!("  NOTE: it differs from the first in its first character, so it cannot get there");
    }

    for _ in 0..COMMITS {
        engine.commit(&reading, target, true)?;
    }
    // It learns on its own time, longer the bigger the base model is. Stopping
    // at the first good answer is only fair because `stability` holds.
    println!("  chosen {COMMITS} times, waiting for the engine to learn");
    let mut after = before.clone();
    for _ in 0..480 {
        sleep(Duration::from_millis(500));
        after = engine.convert(&reading, n_best, "")?;
        if rank(&after, target).is_some_and(|rank| rank < rank_before) {
            break;
        }
    }
    print_ranking("after", &after);
    let rank_after = rank(&after, target);
    println!("  target: rank {rank_before} -> {}", rank_after.unwrap_or(0));
    checks.check(rank_after.is_some_and(|rank| rank < rank_before), "what was chosen has risen");

    // In what order, not where: one that rises pushes the rest down.
    let others =
        |conversion| texts(conversion).into_iter().filter(|text| *text != target).collect::<Vec<_>>();
    let (before, after) = (others(&before), others(&after));
    let moved = (0..before.len()).filter(|&index| after.get(index) != before.get(index)).count();
    println!("  collateral: {moved} of {} other candidates moved", before.len());
    broken(&unrelated, &evaluate(&engine, n_best)?);
    checks.finish()
}

#[cfg(test)]
mod tests {
    use ohagey_core::protocol::Candidate;

    use super::*;

    fn offered(candidates: &[(&str, &str)]) -> Conversion {
        let candidate =
            |&(text, reading): &(&str, &str)| Candidate { text: text.into(), reading: reading.into() };
        Conversion { candidates: candidates.iter().map(candidate).collect(), zenzai_used: true }
    }

    #[test]
    fn the_target_is_one_that_can_rise() {
        let reading = "ふくをきる";
        let all = [
            ("服を着る", reading),
            ("服", "ふく"),
            ("福を切る", reading),
            ("服を切る", reading),
            (reading, reading),
        ];
        assert_eq!(target(&offered(&all), reading), Some(("服を切る", true)));
        assert_eq!(target(&offered(&all[..3]), reading), Some(("福を切る", false)));
        assert_eq!(target(&offered(&all[..2]), reading), None, "only part of the reading");
        assert_eq!(target(&offered(&[]), reading), None);
    }
}
