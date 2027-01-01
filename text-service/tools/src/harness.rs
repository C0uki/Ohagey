//! What the tools have in common: an engine of their own, and the readings
//! whose right answer is known.

use std::error::Error;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use ohagey_client::engine::{Engine, is_running};
use ohagey_core::protocol::{Conversion, Reply, Request};
use windows::Win32::Foundation::{HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, SetHandleInformation};

pub type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// A directory of its own for what the engine keeps, gone afterwards.
pub struct Profile(PathBuf);

impl Profile {
    pub fn new() -> Result<Self> {
        let path = std::env::temp_dir().join(format!("ohagey-tools-{}", std::process::id()));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }

    /// A file where the engine looks for it, as the settings app would leave it.
    pub fn write(&self, name: &str, text: &str) -> Result<()> {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().ok_or("no directory")?)?;
        Ok(std::fs::write(path, text)?)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join("Ohagey").join(name)
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An engine that was started here, so that it can be ended here. Stopping one
/// by name could stop someone else's.
pub struct Started<'a> {
    process: Child,
    engine: Engine,
    /// Not removed while the engine has files open in it.
    _profile: &'a Profile,
}

impl<'a> Started<'a> {
    pub fn new(profile: &'a Profile) -> Result<Self> {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let path =
            std::env::var_os("OHAGEY_ENGINE_PATH").ok_or("OHAGEY_ENGINE_PATH does not name an engine")?;
        if is_running()? {
            return Err("an engine is already running, and this has to start its own: stop it first".into());
        }
        keep_output_to_ourselves();
        let process = Command::new(path)
            .env("LOCALAPPDATA", &profile.0)
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut started = Self { process, engine: Engine::default(), _profile: profile };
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

    /// Most tools measure what the model does, and without one would report
    /// calmly that nothing happens (decision 0034).
    pub fn with_model(profile: &'a Profile) -> Result<Self> {
        let started = Self::new(profile)?;
        match started.ask(&Request::Ping)? {
            Reply::Pong { model_loaded: true, .. } => Ok(started),
            _ => Err("the Zenzai model is not loaded, so there is nothing to measure".into()),
        }
    }

    /// For whoever wants to look at the process afterwards.
    pub fn leave_running(self) {
        std::mem::forget(self);
    }

    pub fn ask(&self, request: &Request) -> Result<Reply> {
        self.engine.ask(request).ok_or_else(|| "the engine stopped answering".into())
    }

    /// Fails if the last request cost the connection.
    pub fn ask_again(&self, request: &Request) -> Result<Reply> {
        self.engine.ask_again(request).ok_or_else(|| "the connection did not survive".into())
    }

    pub fn convert(&self, reading: &str, n_best: u32, preceding: &str) -> Result<Conversion> {
        match self.ask(&Request::Convert { reading, n_best, preceding })? {
            Reply::Converted(conversion) => Ok(conversion),
            other => Err(format!("not a conversion: {other:?}").into()),
        }
    }

    pub fn commit(&self, reading: &str, text: &str, learn: bool) -> Result<()> {
        match self.ask(&Request::Commit { reading, text, learn })? {
            Reply::Committed => Ok(()),
            other => Err(format!("not committed: {other:?}").into()),
        }
    }
}

impl Drop for Started<'_> {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// `std` hands a new process every inheritable handle, our own output among
/// them. An engine left running would hold it open, and whoever reads it through
/// a pipe would wait for the engine to end.
fn keep_output_to_ourselves() {
    for handle in [std::io::stdout().as_raw_handle(), std::io::stderr().as_raw_handle()] {
        // SAFETY: a handle that is not valid is only refused, and a console
        // needs no change.
        let _ = unsafe { SetHandleInformation(HANDLE(handle), HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0)) };
    }
}

#[derive(Default)]
pub struct Checks {
    failures: u32,
}

impl Checks {
    pub fn check(&mut self, ok: bool, what: &str) {
        println!("  [{}] {what}", if ok { "PASS" } else { "FAIL" });
        self.failures += u32::from(!ok);
    }

    pub fn finish(self) -> Result<()> {
        if self.failures > 0 {
            return Err(format!("{} of the checks", self.failures).into());
        }
        println!("\nALL PASSED");
        Ok(())
    }
}

/// `--name=value`, and `--name` for what is only on or off.
pub struct Options(Vec<String>);

impl Options {
    pub fn new(arguments: impl Iterator<Item = String>) -> Self {
        Self(arguments.collect())
    }

    pub fn flag(&mut self, name: &str) -> bool {
        let at = self.0.iter().position(|option| option.strip_prefix("--") == Some(name));
        at.map(|at| self.0.remove(at)).is_some()
    }

    pub fn text(&mut self, name: &str) -> Option<String> {
        let value = |option: &String| {
            Some(option.strip_prefix("--")?.strip_prefix(name)?.strip_prefix('=')?.to_owned())
        };
        let at = self.0.iter().position(|option| value(option).is_some())?;
        value(&self.0.remove(at))
    }

    pub fn number(&mut self, name: &str, default: u32) -> Result<u32> {
        self.text(name)
            .map_or(Ok(default), |value| value.parse().map_err(|_| format!("--{name}: {value}").into()))
    }

    /// A misspelt option would otherwise measure something else.
    pub fn done(self) -> Result<()> {
        if self.0.is_empty() { Ok(()) } else { Err(format!("unknown: {}", self.0.join(" ")).into()) }
    }
}

pub fn texts(conversion: &Conversion) -> Vec<&str> {
    conversion.candidates.iter().map(|candidate| candidate.text.as_str()).collect()
}

/// The first candidate, or nothing.
pub fn top(conversion: &Conversion) -> &str {
    conversion.candidates.first().map_or("", |candidate| &candidate.text)
}

/// Counted from 1, as the user would.
pub fn rank(conversion: &Conversion, text: &str) -> Option<usize> {
    conversion.candidates.iter().position(|candidate| candidate.text == text).map(|index| index + 1)
}

/// With the reading, which tells a partial conversion from a whole one.
pub fn print_ranking(label: &str, conversion: &Conversion) {
    println!("  {label}:");
    for (index, candidate) in conversion.candidates.iter().take(5).enumerate() {
        println!("    {}. {}  [{}]", index + 1, candidate.text, candidate.reading);
    }
}

/// Everyday readings and what each should become: what is learnt for one word
/// must not cost the others (decision 0034).
pub fn evaluation() -> Vec<(&'static str, &'static str)> {
    let lines = include_str!("../eval-set.tsv").lines();
    lines.filter(|line| !line.starts_with('#')).filter_map(|line| line.split_once('\t')).collect()
}

pub fn evaluate(engine: &Started, n_best: u32) -> Result<Vec<Conversion>> {
    evaluation().iter().map(|(reading, _)| engine.convert(reading, n_best, "")).collect()
}

pub fn right(answers: &[Conversion]) -> usize {
    evaluation().iter().zip(answers).filter(|((_, expected), answer)| top(answer) == *expected).count()
}

/// How many were right before and are wrong now.
pub fn broken(before: &[Conversion], after: &[Conversion]) -> usize {
    let mut broken = 0;
    for (((reading, expected), before), after) in evaluation().iter().zip(before).zip(after) {
        if top(before) == *expected && top(after) != *expected {
            println!("    broke: {reading}   {expected}   ->  {}", top(after));
            broken += 1;
        }
    }
    let moved = before.iter().zip(after).filter(|(before, after)| texts(before) != texts(after)).count();
    let (was, is) = (right(before), right(after));
    println!("  unrelated readings disturbed: {moved} of {}", before.len());
    println!(
        "  correct at rank 1: {was} -> {is} of {}   (broke {broken}, fixed {})",
        before.len(),
        is + broken - was
    );
    broken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options() {
        let given = ["--reading=ふく", "--leave-running", "--n-best=7"].map(String::from);
        let mut options = Options::new(given.into_iter());
        assert_eq!(options.text("reading").as_deref(), Some("ふく"));
        assert_eq!(options.text("read"), None);
        assert!(options.flag("leave-running"));
        assert!(!options.flag("leave-running"));
        assert_eq!(options.number("rounds", 3).expect("the default"), 3);
        assert_eq!(options.number("n-best", 3).expect("a number"), 7);
        assert!(options.done().is_ok());
        assert!(Options::new(["--spelt=wrong".into()].into_iter()).done().is_err());
    }

    #[test]
    fn the_evaluation_set_is_read() {
        let all = evaluation();
        assert!(all.len() >= 30, "{}", all.len());
        assert!(all.iter().all(|(reading, expected)| !reading.is_empty() && !expected.trim().is_empty()));
    }
}
