//! Does our own reading and writing of the messages agree with the engine's?
//! (decision 0032)
//!
//! The engine uses the code that swift-protobuf generates. Reading our own
//! messages back would prove nothing.

use ohagey_core::protocol::{Reply, Request};
use ohagey_core::romaji::resolve;

use crate::harness::{Checks, Options, Profile, Result, Started, print_ranking, rank, top};

const INVALID_ARGUMENT: u64 = 1;

pub fn run(mut options: Options) -> Result<()> {
    // For installer/check-installed.ps1, which asks the process where each of
    // its DLLs came from.
    let leave_running = options.flag("leave-running");
    options.done()?;
    let profile = Profile::new()?;
    let engine = Started::new(&profile)?;
    let mut checks = Checks::default();

    println!("ping");
    let Reply::Pong { version, model_loaded, backend } = engine.ask(&Request::Ping)? else {
        return Err("not an answer to a ping".into());
    };
    println!("  version {version}, model loaded: {model_loaded}, backend {backend}");
    checks.check(!version.is_empty(), "the version arrives");
    checks.check(backend != 0, "the backend arrives");

    println!("\nconvert");
    let conversion = engine.convert("へんかん", 5, "")?;
    print_ranking("へんかん", &conversion);
    println!("  zenzaiUsed: {}", conversion.zenzai_used);
    checks.check((1..=5).contains(&conversion.candidates.len()), "as many candidates as asked for");
    checks.check(
        conversion.candidates.first().is_some_and(|candidate| candidate.reading == "へんかん"),
        "the reading comes back as it was sent",
    );
    let sentence = engine.convert("きょうはいいてんきですね", 3, "こんにちは。")?;
    println!("  after こんにちは。: {}", top(&sentence));
    checks.check(!sentence.candidates.is_empty(), "with text before it");

    println!("\na request that cannot be answered (decision 0030)");
    let refused = engine.ask(&Request::Convert { reading: "", n_best: 5, preceding: "" })?;
    checks.check(matches!(refused, Reply::Refused { code: INVALID_ARGUMENT, .. }), "is refused, and why");
    checks.check(engine.ask_again(&Request::Ping).is_ok(), "the connection survives it");

    println!("\nfrom what is typed to candidates");
    for (romaji, kana) in
        [("henkan", "へんかん"), ("nihongo", "にほんご"), ("sannin", "さんにん"), ("gakkou", "がっこう")]
    {
        let reading = resolve(romaji).reading();
        let conversion = engine.convert(&reading, 3, "")?;
        println!("  {romaji} -> {reading} -> {}", top(&conversion));
        checks.check(reading == kana && !conversion.candidates.is_empty(), romaji);
    }

    // Whether anything comes of it shows in the order, and with Zenzai above the
    // learning store only the personal model changes that: see `personalization`.
    println!("\ncommit (decisions 0024, 0025)");
    let second = conversion.candidates.get(1).ok_or("needs two candidates")?;
    for _ in 0..3 {
        engine.commit("へんかん", &second.text, true)?;
        engine.convert("へんかん", 5, "")?;
    }
    let after = engine.convert("へんかん", 5, "")?;
    println!("  {}: rank 2 -> {:?}", second.text, rank(&after, &second.text));
    checks.check(
        conversion.zenzai_used || top(&after) == second.text,
        "without Zenzai, what was chosen is first the next time",
    );

    if leave_running {
        engine.leave_running();
    }
    checks.finish()
}
