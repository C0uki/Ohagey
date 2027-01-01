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
//! is a failure. Compare two engines, or this with the same tool for the C++
//! text service, on one machine: `latency <path of OhageyEngine.exe>`.

use std::error::Error;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use ohagey_client::engine::{Engine, is_running};
use ohagey_core::protocol::{Conversion, Reply, Request};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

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

/// A directory of its own for what the engine keeps, gone afterwards.
struct Profile(PathBuf);

impl Profile {
    fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("ohagey-latency-{}", std::process::id()));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An engine that was started here, so that it can be ended here. Stopping one
/// by name could stop someone else's.
struct Started {
    process: Child,
    engine: Engine,
}

impl Started {
    fn new(path: &Path, profile: &Profile) -> Result<Self> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let process = Command::new(path)
            .env("LOCALAPPDATA", &profile.0)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut started = Self { process, engine: Engine::default() };
        let begun = Instant::now();
        // Waited for, because asking would start another one.
        while !is_running()? {
            if let Some(status) = started.process.try_wait()? {
                return Err(format!("the engine ended while starting: {status}").into());
            }
            if begun.elapsed() > Duration::from_secs(60) {
                return Err("the engine never started listening".into());
            }
            sleep(Duration::from_millis(5));
        }
        Ok(started)
    }

    fn time(&self, request: &Request) -> Result<(Duration, Reply)> {
        let asked = Instant::now();
        let reply = self.engine.ask(request);
        let took = asked.elapsed();
        match reply {
            None => Err("the engine stopped answering".into()),
            Some(Reply::Refused { code, message }) => Err(format!("refused: {code} {message}").into()),
            Some(reply) => Ok((took, reply)),
        }
    }

    fn convert(&self, reading: &str) -> Result<(Duration, Conversion)> {
        // 0 is what the text service asks for: as many as the engine likes.
        match self.time(&Request::Convert { reading, n_best: 0, preceding: "" })? {
            (took, Reply::Converted(conversion)) => Ok((took, conversion)),
            _ => Err("not an answer to a conversion".into()),
        }
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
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

fn main() -> Result<()> {
    let path = PathBuf::from(std::env::args_os().nth(1).ok_or("usage: latency <path of OhageyEngine.exe>")?);
    if is_running()? {
        return Err("an engine is already running, and this has to start its own".into());
    }
    let profile = Profile::new()?;
    println!("engine: {}", path.display());

    println!("\nfirst conversion of a new engine (ms)");
    let mut zenzai = true;
    for (name, pause, readings) in FIRST {
        let mut times = vec![];
        for reading in readings {
            let started = Started::new(&path, &profile)?;
            sleep(pause);
            let (took, conversion) = started.convert(reading)?;
            times.push(took);
            zenzai &= conversion.zenzai_used;
        }
        report(name, &times, MS);
    }

    let started = Started::new(&path, &profile)?;
    sleep(A_WORD);
    started.convert("はじめ")?;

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
            let (took, conversion) = started.convert(reading)?;
            times.push(took);
            zenzai &= conversion.zenzai_used;
            // What really comes between two conversions, and it leaves the
            // converter in another state than a conversion does.
            if let Some(text) = conversion.candidates.first() {
                commits.push(started.time(&Request::Commit { reading, text, learn: false })?.0);
            }
        }
    }
    let mut pings = vec![];
    for _ in 0..PINGS {
        pings.push(started.time(&Request::Ping)?.0);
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
