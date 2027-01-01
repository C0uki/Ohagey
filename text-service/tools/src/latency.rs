//! How long does a conversion take? (decisions 0015, 0028)
//!
//! The first one after the engine starts, every one after that, and the round
//! trip alone, which is all that depends on the text service.
//!
//! Measuring this the obvious way gives answers up to ten times too good
//! (docs/local-setup.md), so no reading is converted twice by one engine,
//! nothing is learnt, and starting a process is never part of a time.
//!
//! The numbers belong to the machine as much as to the engine, so none of them
//! is a failure. Compare two engines on one machine, and a release build: a
//! debug one is several times slower.

use std::thread::sleep;
use std::time::{Duration, Instant};

use ohagey_core::protocol::{Conversion, Request};

use crate::harness::{Options, Profile, Result, Started, top};

/// Long enough for the engine to finish what it does on its own at startup, and
/// about as long as it takes someone to type a word.
const A_WORD: Duration = Duration::from_secs(3);

/// Stops early on a slow machine, which is reported.
const WARM_BUDGET: Duration = Duration::from_secs(45);

const PINGS: usize = 1000;

/// One per engine, all of the same length, and none of them used below.
const FIRST: [(&str, Duration, [&str; 3]); 2] = [
    ("asked right away", Duration::ZERO, ["やさい", "つくえ", "かがみ"]),
    ("asked 3 seconds later", A_WORD, ["さかな", "めがね", "はさみ"]),
];

/// By length, because that is what the time depends on.
const WARM: [(&str, &[&str]); 4] = [
    (
        "2-3 characters",
        &[
            "はし",
            "あめ",
            "かわ",
            "そら",
            "いぬ",
            "みち",
            "ほん",
            "ゆき",
            "さくら",
            "てがみ",
            "でんわ",
            "くるま",
            "しごと",
            "りんご",
            "とけい",
            "まくら",
        ],
    ),
    (
        "4-7 characters",
        &[
            "がっこう",
            "かいぎしつ",
            "しんかんせん",
            "としょかん",
            "れいぞうこ",
            "でんしれんじ",
            "きかんしえん",
            "こうじょう",
            "たいふう",
            "けんきゅう",
            "せつめいしょ",
            "ゆうびんきょく",
            "はなしあい",
            "おもいだす",
            "しんぶんし",
            "ちゅうしゃ",
        ],
    ),
    (
        "8-14 characters",
        &[
            "あしたはやすみです",
            "えきまでむかえにいく",
            "しりょうをおくりました",
            "でんしゃがおくれている",
            "かいぎのじかんをかえる",
            "まどをあけてください",
            "ばんごはんをつくった",
            "あたらしいくつをかう",
            "にもつがとどきました",
            "としょかんでべんきょう",
            "はるになるとあたたかい",
            "いすにすわってまつ",
        ],
    ),
    (
        "15+ characters",
        &[
            "らいしゅうのよていをかくにんしてください",
            "ともだちといっしょにえいがをみにいきました",
            "このもんだいのこたえをおしえてほしいです",
            "あさはやくおきてこうえんをさんぽしました",
            "しんせいしょになまえとじゅうしょをかく",
            "うみのちかくにあるちいさなまちにすんでいる",
        ],
    ),
];

/// How long until the candidates are there. 0 is what the text service asks for:
/// as many as the engine likes.
fn convert(engine: &Started, reading: &str) -> Result<(Duration, Conversion)> {
    let asked = Instant::now();
    let conversion = engine.convert(reading, 0, "")?;
    Ok((asked.elapsed(), conversion))
}

/// Nearest rank: always a time that was really measured.
fn percentile(sorted: &[Duration], percent: usize) -> Duration {
    sorted[(sorted.len() * percent).div_ceil(100).max(1) - 1]
}

fn report(name: &str, times: &[Duration], unit: Duration) {
    if times.is_empty() {
        return println!("  {name:<28}   not measured");
    }
    let mut times = times.to_vec();
    times.sort();
    let show = |time: Duration| time.as_secs_f64() / unit.as_secs_f64();
    println!(
        "  {name:<28}   n {:4}   p50 {:6.0}   p95 {:6.0}   max {:6.0}",
        times.len(),
        show(percentile(&times, 50)),
        show(percentile(&times, 95)),
        show(times[times.len() - 1]),
    );
}

const MS: Duration = Duration::from_millis(1);
const US: Duration = Duration::from_micros(1);

pub fn run(options: Options) -> Result<()> {
    options.done()?;
    let profile = Profile::new()?;

    println!("first conversion of a new engine (ms)");
    let mut zenzai = true;
    for (name, pause, readings) in FIRST {
        let mut times = vec![];
        for reading in readings {
            let engine = Started::new(&profile)?;
            sleep(pause);
            let (took, conversion) = convert(&engine, reading)?;
            times.push(took);
            zenzai &= conversion.zenzai_used;
        }
        report(name, &times, MS);
    }

    let engine = Started::new(&profile)?;
    sleep(A_WORD);
    convert(&engine, "はじめ")?;

    // In turn, so that running out of time shortens each of the groups rather
    // than losing the last.
    let mut groups = WARM.map(|_| vec![]);
    let mut commits = vec![];
    let begun = Instant::now();
    let longest = WARM.iter().map(|(_, readings)| readings.len()).max().unwrap_or(0);
    'all: for index in 0..longest {
        for (times, (_, readings)) in groups.iter_mut().zip(WARM) {
            let Some(reading) = readings.get(index) else { continue };
            if begun.elapsed() > WARM_BUDGET {
                println!("stopped early: this machine is too slow for the whole list");
                break 'all;
            }
            let (took, conversion) = convert(&engine, reading)?;
            times.push(took);
            zenzai &= conversion.zenzai_used;
            // What really comes between two conversions, and it leaves the
            // converter in another state than a conversion does.
            let asked = Instant::now();
            engine.commit(reading, top(&conversion), false)?;
            commits.push(asked.elapsed());
        }
    }
    let mut pings = vec![];
    for _ in 0..PINGS {
        let asked = Instant::now();
        engine.ask(&Request::Ping)?;
        pings.push(asked.elapsed());
    }

    println!("\nafter that (ms, every reading different)");
    for ((name, _), times) in WARM.iter().zip(&groups) {
        report(name, times, MS);
    }
    report("all", &groups.concat(), MS);
    report("commit", &commits, MS);

    println!("\nthe round trip alone (microseconds)");
    report("ping", &pings, US);

    if zenzai {
        println!("\nZenzai: in use");
    } else {
        println!("\nZenzai: NOT in use, so these times say nothing about a real install");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percentile_is_one_of_the_times() {
        let times: Vec<_> = (1..=50).map(Duration::from_millis).collect();
        assert_eq!(percentile(&times, 50), times[24]);
        assert_eq!(percentile(&times, 95), times[47]);
        assert_eq!(percentile(&times[..3], 50), times[1]);
        assert_eq!(percentile(&times[..1], 95), times[0]);
    }

    #[test]
    fn no_reading_is_converted_twice() {
        let warm = WARM.iter().flat_map(|(_, readings)| readings.iter());
        let all: Vec<_> = FIRST.iter().flat_map(|(_, _, readings)| readings).chain(warm).collect();
        let different: std::collections::HashSet<_> = all.iter().collect();
        assert_eq!(different.len(), all.len());
    }
}
