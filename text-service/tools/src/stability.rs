//! Does the same reading always convert the same way? (decisions 0032, 0034)
//!
//! It did not: the converter kept the last lattice, and the first two candidates
//! changed places at every call. Anything that converts until it likes the
//! answer, as `personalization` does, only measures something if this holds.

use std::thread::sleep;
use std::time::{Duration, Instant};

use crate::harness::{Checks, Options, Profile, Result, Started, print_ranking, texts};

const READING: &str = "きしゃのきしゃ";

pub fn run(mut options: Options) -> Result<()> {
    let n_best = options.number("n-best", 20)?;
    let rounds = options.number("rounds", 60)?.max(2);
    options.done()?;
    let profile = Profile::new()?;
    let engine = Started::with_model(&profile)?;

    let first = engine.convert(READING, n_best, "")?;
    print_ranking("the first time", &first);
    let mut different = 0;
    let mut times = vec![];
    for round in 2..=rounds {
        // As long as `personalization` waits, so that what depends on time has
        // the same chance to happen.
        sleep(Duration::from_millis(500));
        let asked = Instant::now();
        let again = engine.convert(READING, n_best, "")?;
        times.push(asked.elapsed());
        if texts(&again) != texts(&first) {
            if different == 0 {
                print_ranking(&format!("the first that differs, number {round}"), &again);
            }
            different += 1;
        }
    }
    let mean = times.iter().sum::<Duration>() / times.len() as u32;
    let worst = times.iter().max().copied().unwrap_or_default();
    println!("\n  {different} of {} differed from the first", times.len());
    println!("  mean {} ms, worst {} ms", mean.as_millis(), worst.as_millis());

    let mut checks = Checks::default();
    checks.check(different == 0, "the same reading converts the same way every time");
    checks.finish()
}
