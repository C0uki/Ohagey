//! Does a registered word convert, and at no cost to the others? (decisions
//! 0026, 0036)
//!
//! It once went into the personal model as well, which put it first and broke 18
//! of 30 unrelated conversions. Now it has only its cost in the lattice, and
//! where Zenzai puts it is reported, not checked.

use ohagey_core::protocol::{Reply, Request};

use crate::harness::{
    Checks, Options, Profile, Result, Started, broken, evaluate, print_ranking, rank, right,
};

const INVALID_ARGUMENT: u64 = 1;
/// Means nothing to the built-in dictionary.
const READING: &str = "おはぎー";
const WORD: &str = "Ohagey";

pub fn run(options: Options) -> Result<()> {
    options.done()?;
    let profile = Profile::new()?;
    let engine = Started::new(&profile)?;
    let mut checks = Checks::default();

    let unrelated = evaluate(&engine, 5)?;
    let before = engine.convert(READING, 5, "")?;
    print_ranking("before", &before);
    checks.check(rank(&before, WORD).is_none(), "the word is not a candidate yet");
    checks.check(
        right(&unrelated) * 2 > unrelated.len(),
        "the unrelated readings convert, so that they could break",
    );

    let register = Request::Register { reading: READING, word: WORD, part_of_speech: "propernoun" };
    checks.check(engine.ask(&register)? == Reply::Registered, "the engine accepts the word");
    let after = engine.convert(READING, 5, "")?;
    print_ranking("right away", &after);
    checks.check(rank(&after, WORD).is_some(), "it is a candidate right away");
    checks.check(broken(&unrelated, &evaluate(&engine, 5)?) == 0, "it breaks nothing else");
    checks.check(profile.path("userdict.tsv").exists(), "it is written down");

    println!("\na word that could never match");
    // Words are looked up by kana, so this would be stored and never found.
    let refused =
        engine.ask(&Request::Register { reading: "御萩", word: "おはぎ", part_of_speech: "noun" })?;
    println!("  {refused:?}");
    checks.check(matches!(refused, Reply::Refused { code: INVALID_ARGUMENT, .. }), "is refused, and why");
    checks.check(rank(&engine.convert(READING, 5, "")?, WORD).is_some(), "the other still converts");
    checks.finish()
}
