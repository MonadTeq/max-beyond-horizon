//! Script execution: the file runner and the step driver.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// Parses and runs a script file.
    pub fn run_file(&mut self, path: impl AsRef<Path>) -> QaReport {
        let path = path.as_ref();

        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                return QaReport {
                    passed: false,
                    failures: vec![format!("{}: {error}", path.display())],
                    log: format!("# qa_run: не прочитан {}: {error}\n", path.display()),
                    shots: Vec::new(),
                    frames: 0,
                }
            }
        };

        match script::parse_script(&text) {
            Ok(steps) => self.run(&steps, &path.display().to_string()),
            Err(error) => {
                let message = format!("{}: {error}", path.display());

                QaReport {
                    passed: false,
                    failures: vec![message.clone()],
                    log: format!("# qa_run: {message}\n"),
                    shots: Vec::new(),
                    frames: 0,
                }
            }
        }
    }
    /// Runs the parsed steps.
    pub fn run(&mut self, steps: &[Step], title: &str) -> QaReport {
        self.log.clear();
        self.shots.clear();
        self.frames = 0;
        self.detail = None;
        self.burst_serial = 0;

        self.log
            .push_str(&format!("# qa_run: {title} ({} шагов)\n", steps.len()));
        // P4 (TC-1108): memory at the start of the run — so that the soak log shows the
        // RSS growth between "before" and "after", not only the absolute value.
        let mem_start = crate::mem::process_memory();
        self.log
            .push_str(&format!("# mem start: {}\n", crate::mem::memory_line()));
        crate::profile::reset();

        let mut failures = Vec::new();

        for (index, step) in steps.iter().enumerate() {
            self.detail = None;
            let head = format!("[{:03}] {}", index + 1, step.source);

            match self.execute(&step.command) {
                Ok(Flow::Continue) => {
                    let detail = self
                        .detail
                        .as_ref()
                        .map(|detail| format!(" ({detail})"))
                        .unwrap_or_default();
                    self.log.push_str(&format!("{head} -> ok{detail}\n"));
                }
                Ok(Flow::Exit) => {
                    self.log.push_str(&format!("{head} -> exit\n"));
                    break;
                }
                Err(error) => {
                    self.log.push_str(&format!("{head} -> FAIL: {error}\n"));
                    failures.push(format!("строка {}: {error}", step.line));
                    break;
                }
            }
        }

        let passed = failures.is_empty();

        let mem_end = crate::mem::process_memory();
        let delta = match (mem_start, mem_end) {
            (Some(start), Some(end)) => format!(" (delta={:+} KiB)", end.growth_kb(start)),
            _ => String::new(),
        };
        self.log.push_str(&format!(
            "# mem end: {}{delta}\n",
            crate::mem::memory_line()
        ));
        // P4: tick profile — only when `MAX_TICK_PROFILE=1` is enabled
        // (otherwise the counters are empty and the line would be noise).
        if crate::profile::enabled() {
            self.log.push_str(&crate::profile::summary());
            self.log.push('\n');
        }

        self.log.push_str(&format!(
            "RESULT: {} · кадров {}, PNG {}\n",
            if passed { "PASS" } else { "FAIL" },
            self.frames,
            self.shots.len()
        ));

        QaReport {
            passed,
            failures,
            log: self.log.clone(),
            shots: self.shots.clone(),
            frames: self.frames,
        }
    }
}
