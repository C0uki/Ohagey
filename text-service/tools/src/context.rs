//! Does the text already on screen change the conversion? (decisions 0007, 0034)
//!
//! Each of these readings is ambiguous, and is converted after two texts that
//! should pull it in opposite directions. How often that picks the word a person
//! would is reported. What is checked is that it can change the answer at all:
//! if it never does, the text is not reaching the model.

use crate::harness::{Checks, Options, Profile, Result, Started, top};

/// The reading, and twice what comes before it and the word that it then means.
/// Only the word: 作る and つくる are both right after 機械を.
const AMBIGUOUS: [(&str, [(&str, &str); 2]); 5] = [
    ("きしゃがきた", [("しんぶんしゃの", "記者"), ("えきに", "汽車")]),
    ("はしをつかう", [("かわをわたるのに", "橋"), ("ごはんのときは", "箸")]),
    ("こうえんにいく", [("こどもと", "公園"), ("きょうじゅの", "講演")]),
    ("きかいをつくる", [("こうじょうで", "機械"), ("つぎの", "機会")]),
    ("かていをみる", [("けいさんの", "過程"), ("それぞれの", "家庭")]),
];

pub fn run(options: Options) -> Result<()> {
    options.done()?;
    let profile = Profile::new()?;
    let engine = Started::with_model(&profile)?;
    let (mut moved, mut wanted, mut wanted_alone) = (0, 0, 0);
    for (reading, contexts) in AMBIGUOUS {
        let alone = engine.convert(reading, 5, "")?;
        println!("{reading}\n  (nothing before it) -> {}", top(&alone));
        let mut answers = vec![];
        for (before, word) in contexts {
            let conversion = engine.convert(reading, 5, before)?;
            let is_wanted = top(&conversion).contains(word);
            println!(
                "  {before} -> {}   [{} {word}]",
                top(&conversion),
                if is_wanted { "wanted" } else { "MISSED" }
            );
            wanted += u32::from(is_wanted);
            wanted_alone += u32::from(top(&alone).contains(word));
            answers.push(top(&conversion).to_owned());
        }
        moved += u32::from(answers[0] != answers[1]);
    }
    let count = AMBIGUOUS.len();
    println!("\n  the two texts led to different answers for {moved} of {count} readings");
    println!("  the word a person would pick: {wanted} of {}", count * 2);
    // One answer for two situations, so half of them cannot be won.
    println!("  ... and {wanted_alone} with nothing before it, where {count} would be the most");

    let mut checks = Checks::default();
    checks.check(moved > 0, "the text before it reaches the model and changes the answer");
    checks.finish()
}
