//! Runtime diagnostics: the panic hook and the shared log-file path.
//!
//! `--uat` installs [`install_panic_hook`]: a crash prints the usual message to
//! stderr **and** appends the same text plus a captured backtrace to
//! `logs/maxgame.log` — the file the `tracing` `fmt` sink already writes
//! ([`crate::telemetry::init_logging`]). The windowed build has no console, so
//! without this hook the only artifact of a crash is an empty window.
//!
//! Observation only: the hook formats the panic of the standard library, it
//! never touches the simulation, the RNG or the snapshot, and the process still
//! aborts the thread exactly as the default hook would (an unwind is not
//! swallowed).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

/// The log file of the run: `logs/maxgame.log`, `MAXBRH_LOG_FILE` overrides.
///
/// The same path is used by the `tracing` sink of [`crate::telemetry`], so a
/// crash report appears next to the game log it belongs to.
pub fn log_path() -> PathBuf {
    std::env::var("MAXBRH_LOG_FILE")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("logs").join("maxgame.log"))
}

/// Installs the panic hook of the run.
///
/// `backtrace` — the UAT request (`--uat`): `RUST_BACKTRACE=full` is set when
/// the environment does not name a value, so nested library panics that format
/// their own report also keep the frames. A run without `--uat` still appends
/// the crash to the log, only without a forced backtrace; an explicit
/// `RUST_BACKTRACE=0` is honoured.
///
/// A second call replaces the previous hook (the standard library keeps one
/// global hook); the client installs it once, from `main`.
pub fn install_panic_hook(backtrace: bool) {
    if backtrace && std::env::var_os("RUST_BACKTRACE").is_none() {
        std::env::set_var("RUST_BACKTRACE", "full");
    }

    // An operator-requested backtrace wins even without `--uat`; `0` keeps the
    // short message (the default-hook semantics).
    let backtrace = backtrace || backtrace_requested();
    let path = log_path();

    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        let thread = thread.name().unwrap_or("<unnamed>");
        let location = info.location().map(|location| location.to_string());
        let message = payload_text(info.payload());
        let backtrace = backtrace.then(std::backtrace::Backtrace::force_capture);
        let text = panic_text(thread, location.as_deref(), &message, backtrace.as_ref());

        // The hook must never panic: a failing write is dropped, the stderr
        // report below still reaches a console when one is attached.
        let _ = std::io::stderr().write_all(text.as_bytes());
        let _ = append_to_log(&path, &text);
    }));
}

/// Whether `RUST_BACKTRACE` asks for a backtrace (`full`, `1`, `yes`, …).
fn backtrace_requested() -> bool {
    std::env::var("RUST_BACKTRACE")
        .map(|value| {
            let value = value.trim().to_ascii_lowercase();
            !value.is_empty() && value != "0"
        })
        .unwrap_or(false)
}

/// The panic payload as text: `&str` and `String` cover every standard panic.
fn payload_text(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "<non-string panic payload>".to_owned()
    }
}

/// Text of one crash report (stderr and the log file receive the same bytes).
fn panic_text(
    thread: &str,
    location: Option<&str>,
    message: &str,
    backtrace: Option<&std::backtrace::Backtrace>,
) -> String {
    let mut text = String::from("\n=== maxgame panic ===\n");
    text.push_str(&format!(
        "unix_time={}\n",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0)
    ));
    text.push_str(&format!("thread={thread}\n"));
    text.push_str(&format!("location={}\n", location.unwrap_or("<unknown>")));
    text.push_str(&format!("message={message}\n"));

    if let Some(backtrace) = backtrace {
        text.push_str("backtrace:\n");
        text.push_str(&backtrace.to_string());
    } else {
        text.push_str("backtrace: <disabled; run with --uat or RUST_BACKTRACE=full>\n");
    }

    text
}

/// Appends one report to `path`, creating the log directory.
fn append_to_log(path: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A unique temporary directory without external crates.
    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "max_app_diagnostics_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn panic_text_carries_thread_location_and_message() {
        let text = panic_text("main", Some("src/foo.rs:7:9"), "boom", None);

        assert!(text.contains("=== maxgame panic ==="));
        assert!(text.contains("thread=main"));
        assert!(text.contains("location=src/foo.rs:7:9"));
        assert!(text.contains("message=boom"));
        assert!(
            text.contains("backtrace: <disabled"),
            "a short report names the flag: {text}"
        );

        let unknown = panic_text("<unnamed>", None, "no location", None);
        assert!(unknown.contains("location=<unknown>"));
    }

    #[test]
    fn panic_text_includes_the_captured_backtrace() {
        let backtrace = std::backtrace::Backtrace::force_capture();
        let text = panic_text("worker", Some("src/bar.rs:1:1"), "kaput", Some(&backtrace));

        assert!(text.contains("backtrace:\n"), "{text}");
        assert!(
            !text.contains("backtrace: <disabled"),
            "the captured frames must replace the placeholder"
        );
    }

    #[test]
    fn the_report_is_appended_to_a_fresh_log_file() {
        let dir = temp_dir("append");
        let path = dir.join("nested").join("maxgame.log");

        append_to_log(&path, "first\n").expect("the log directory is created");
        append_to_log(&path, "second\n").expect("the second report is appended");

        let text = std::fs::read_to_string(&path).expect("log file");
        assert!(text.contains("first"));
        assert!(text.contains("second"));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_payload_keeps_str_and_string_messages() {
        let str_value: &str = "static text";
        let str_payload: &(dyn std::any::Any + Send) = &str_value;
        let string_value = String::from("owned text");
        let string_payload: &(dyn std::any::Any + Send) = &string_value;

        assert_eq!(payload_text(str_payload), "static text");
        assert_eq!(payload_text(string_payload), "owned text");
    }
}
