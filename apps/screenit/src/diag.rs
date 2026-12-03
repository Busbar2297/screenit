//! Log file for problems the user cannot otherwise see: the app has no console.
//!
//! Panics and startup failures are always written to `<data dir>\logs\screenit.log`. Start with
//! `--log` (or `--log=debug`), or set `SCREENIT_LOG=1` (or `debug`), to also record startup steps
//! and the UI toolkit's own messages.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MAX_BYTES: u64 = 1024 * 1024;

static FILE: OnceLock<PathBuf> = OnceLock::new();
static LOGGER: Logger = Logger;

pub fn init(data_dir: &Path, args: &[String]) {
    let dir = data_dir.join("logs");
    let path = dir.join("screenit.log");
    let _ = std::fs::create_dir_all(&dir);
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_BYTES) {
        let _ = std::fs::rename(&path, dir.join("screenit.old.log"));
    }
    let _ = FILE.set(path);
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let trace = std::backtrace::Backtrace::force_capture();
        write("PANIC", &format!("{info}\n{trace}"));
        default_hook(info);
    }));
    let env = std::env::var("SCREENIT_LOG").ok();
    if let Some(level) = verbosity(args, env.as_deref()) {
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(level);
        }
        log::info!(
            "screenIt {} starting, args {:?}",
            env!("CARGO_PKG_VERSION"),
            args.get(1..).unwrap_or_default()
        );
    }
}

fn verbosity(args: &[String], env: Option<&str>) -> Option<log::LevelFilter> {
    let env = env.map(str::trim).filter(|v| !v.is_empty() && *v != "0");
    let debug = env.is_some_and(|v| v.eq_ignore_ascii_case("debug"))
        || args.iter().any(|a| a == "--log=debug");
    if debug {
        Some(log::LevelFilter::Debug)
    } else if env.is_some() || args.iter().any(|a| a == "--log") {
        Some(log::LevelFilter::Info)
    } else {
        None
    }
}

/// Append one line, whether or not verbose logging is on.
pub fn write(level: &str, msg: &str) {
    let Some(path) = FILE.get() else {
        return;
    };
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(f, "{now} [{level}] {msg}");
    }
}

pub fn path() -> Option<&'static Path> {
    FILE.get().map(PathBuf::as_path)
}

struct Logger;

impl log::Log for Logger {
    fn enabled(&self, meta: &log::Metadata) -> bool {
        meta.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) {
            write(
                record.level().as_str(),
                &format!("{}: {}", record.target(), record.args()),
            );
        }
    }

    fn flush(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::LevelFilter;

    fn args(a: &[&str]) -> Vec<String> {
        std::iter::once("screenit")
            .chain(a.iter().copied())
            .map(String::from)
            .collect()
    }

    #[test]
    fn verbose_logging_is_off_unless_asked_for() {
        assert_eq!(verbosity(&args(&[]), None), None);
        assert_eq!(verbosity(&args(&["--minimized"]), Some("0")), None);
        assert_eq!(verbosity(&args(&[]), Some("  ")), None);
        assert_eq!(verbosity(&args(&["--log"]), None), Some(LevelFilter::Info));
        assert_eq!(verbosity(&args(&[]), Some("1")), Some(LevelFilter::Info));
        assert_eq!(
            verbosity(&args(&["--log=debug"]), None),
            Some(LevelFilter::Debug)
        );
        assert_eq!(
            verbosity(&args(&[]), Some("DEBUG")),
            Some(LevelFilter::Debug)
        );
    }
}
