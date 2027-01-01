//! What does choosing a candidate change, with and without the personal model?
//! (decision 0034)
//!
//! build-and-run-learning.ps1 runs this once with personalisation off and once
//! with it on, which is the only way to tell its work from that of the
//! converter's own learning store. Decision 0034 mistook one for the other three
//! times. It reports; what the numbers mean depends on the reading.

use std::thread::sleep;
use std::time::Duration;

use crate::harness::{Options, Profile, Result, Started, print_ranking, rank, texts};

pub fn run(mut options: Options) -> Result<()> {
    // The personal model cannot touch the first character of a candidate. All
    // the alternatives for this one differ there, so it shows the learning store
    // alone; ふくをきる has two that do not.
    let reading = options.text("reading").unwrap_or_else(|| "きしゃのきしゃ".into());
    // Learning again takes as long as the base model is big, and measuring
    // before it is done looks like personalisation doing nothing.
    let settle = Duration::from_secs(options.number("settle-seconds", 20)?.into());
    options.done()?;
    let profile = Profile::new()?;
    let engine = Started::with_model(&profile)?;

    let before = engine.convert(&reading, 5, "")?;
    print_ranking("before", &before);
    // What a user corrects when the first guess is wrong.
    let target = &before.candidates.get(1).ok_or("needs two candidates")?.text;
    println!("  target: {target}");

    // A word corrected a few times in an afternoon, and after a week of it.
    let mut done = 0;
    for total in [3, 40] {
        for _ in done..total {
            // The engine only learns what it remembers having offered.
            engine.convert(&reading, 5, "")?;
            engine.commit(&reading, target, true)?;
        }
        done = total;
        // Not until the answer is the one hoped for: always as long.
        sleep(settle);

        let mut ranks = vec![];
        let mut after = before.clone();
        for _ in 0..5 {
            after = engine.convert(&reading, 5, "")?;
            ranks.push(rank(&after, target).map_or("gone".into(), |rank| rank.to_string()));
        }
        print_ranking(&format!("chosen {total} times"), &after);
        println!("    the target, five times in a row: {}", ranks.join(", "));
        let others = texts(&before).into_iter().filter(|text| text != target);
        let kept = others.filter(|text| rank(&after, text).is_some()).count();
        println!("    of the {} others, still there: {kept}", before.candidates.len() - 1);
    }
    Ok(())
}
