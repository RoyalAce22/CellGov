//! The log files of one run.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::capped::{cut_text, Limits, LogFile, LIMITS};
use crate::dump::{without_dumps, without_marks};
use crate::folder::{GAME_FILE, KERNEL_FILE, LOG_FILE, MEMORY_FILE, TIMELINE_FILE};
use crate::guest_text::{OpenLines, TextSource};
use crate::head::{duration_text, Head};
use crate::record::{further_lines, guest_line, passes, record};
use crate::Level;

/// The warning about `error`, a refusal of the host for the log `name`.
fn refusal(name: &str, error: &io::Error) -> String {
    format!("boot log: {name}: {error}")
}

/// A warning about one of the logs.
#[derive(Debug)]
struct Notice {
    text: String,
    /// Whether [`TIMELINE_FILE`] gets it too, if [`LOG_FILE`] gets it.
    in_timeline: bool,
    /// Whether the terminal shows it.
    is_shown: bool,
    /// Whether it is the marker of dropped bytes. No filter drops such a notice.
    is_marker: bool,
}

/// The log files of a run. A record is never in two files of one log.
#[derive(Debug)]
pub(crate) struct RunFiles {
    run: PathBuf,
    limits: Limits,
    kernel: LogFile,
    game: LogFile,
    /// [`LOG_FILE`].
    own: LogFile,
    timeline: LogFile,
    /// [`MEMORY_FILE`], from the first dump on. `Err` says that the host
    /// refused it.
    memory: Option<Result<LogFile, ()>>,
    /// Where the duration of the run is in both heads.
    duration_at: u64,
    /// Whether the logs have the messages at [`Level::Warn`].
    warns: bool,
    open: OpenLines,
    notices: VecDeque<Notice>,
    /// The warnings that the terminal did not show yet.
    unshown: Vec<String>,
}

/// One of the logs with lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextLog {
    Own,
    Timeline,
    Memory,
}

impl RunFiles {
    /// Creates the first file of each log in the folder `run`, and writes `head`
    /// to [`LOG_FILE`] and [`TIMELINE_FILE`]. The logs have the warnings about
    /// themselves only if `lowest` lets them pass. The marker of a gap is always
    /// there.
    ///
    /// # Errors
    ///
    /// Returns the host's error if it refuses a file or a line.
    pub(crate) fn create(run: &Path, head: &Head, lowest: Level) -> io::Result<Self> {
        let create = |name| LogFile::create(run, name, LIMITS);
        let mut files = Self {
            run: run.to_path_buf(),
            limits: LIMITS,
            kernel: create(KERNEL_FILE)?,
            game: create(GAME_FILE)?,
            own: create(LOG_FILE)?,
            timeline: create(TIMELINE_FILE)?,
            memory: None,
            duration_at: head.duration_at,
            warns: passes(Level::Warn, lowest),
            open: OpenLines::default(),
            notices: VecDeque::new(),
            unshown: Vec::new(),
        };
        files.own.write_whole(0, &head.text, files.warns)?;
        files.timeline.write_whole(0, &head.text, files.warns)?;
        Ok(files)
    }

    /// Gives each log these `limits`.
    #[cfg(test)]
    pub(crate) fn limit(&mut self, limits: Limits) {
        self.limits = limits;
        let Self {
            kernel,
            game,
            own,
            timeline,
            ..
        } = self;
        for log in [kernel, game, own, timeline] {
            log.limits = limits;
        }
    }

    /// Adds the message `text`, which came after `step` steps, and `calls`, the
    /// history of the run at that time. Its dumps go to [`MEMORY_FILE`].
    ///
    /// If `passes` is false, the logs get only the dumps.
    pub(crate) fn message(
        &mut self,
        step: u64,
        level: Level,
        text: &str,
        calls: Option<&str>,
        passes: bool,
    ) {
        let dumped = without_dumps(text);
        if dumped.is_some() {
            let whole = record(Some(step), level, &without_marks(text));
            self.add(TextLog::Memory, step, &whole);
        }
        if passes {
            let own = record(Some(step), level, dumped.as_deref().unwrap_or(text));
            let whole = own + &calls.map(further_lines).unwrap_or_default();
            self.add(TextLog::Own, step, &whole);
            self.add(TextLog::Timeline, step, &whole);
        }
        self.write_notices(step);
    }

    /// Adds a message with no place among the steps, and its `calls`, to
    /// [`LOG_FILE`].
    pub(crate) fn aside(&mut self, step: u64, level: Level, text: &str, calls: Option<&str>) {
        let calls = calls.map(further_lines).unwrap_or_default();
        self.add(TextLog::Own, step, &(record(None, level, text) + &calls));
        self.write_notices(step);
    }

    /// Adds the next `bytes` that `source` prints, after `step` steps.
    pub(crate) fn guest_text(&mut self, step: u64, source: TextSource, bytes: &[u8]) {
        let log = match source {
            TextSource::Kernel => &mut self.kernel,
            TextSource::Game { .. } => &mut self.game,
        };
        let (was_cut, old_gap) = (log.is_cut(), log.gap());
        let written = log.write(bytes);
        let name = log.name;
        let cut = (log.is_cut() && !was_cut).then(|| cut_text(name, log.limits.start));
        let gap = log.gap().filter(|gap| Some(*gap) != old_gap);
        // The terminal shows the cut, but no marker of a gap.
        let notice = |text, is_marker: bool| Notice {
            text,
            in_timeline: true,
            is_shown: !is_marker,
            is_marker,
        };
        self.notices.extend(cut.map(|text| notice(text, false)));
        self.notices
            .extend(gap.map(|gap| notice(gap.text(name), true)));
        let refused = written.err();
        self.notices
            .extend(refused.map(|error| notice(refusal(name, &error), false)));
        let lines = self.open.add(source, bytes);
        self.guest_lines(step, &lines);
        self.write_notices(step);
    }

    /// Adds the part of each line that the guest did not end.
    pub(crate) fn end_lines(&mut self, step: u64) {
        let lines = self.open.take();
        self.guest_lines(step, &lines);
        self.write_notices(step);
    }

    fn guest_lines(&mut self, step: u64, lines: &[(TextSource, String)]) {
        for (source, line) in lines {
            self.add(TextLog::Timeline, step, &guest_line(step, *source, line));
        }
    }

    /// Writes the duration `time` of the run to both heads.
    pub(crate) fn set_duration(&mut self, time: Duration) {
        let text = duration_text(time);
        for log in [&self.own, &self.timeline] {
            if let Err(error) = log.overwrite(self.duration_at, text.as_bytes()) {
                self.unshown.push(refusal(log.name, &error));
            }
        }
    }

    /// Takes the warnings that the terminal did not show yet.
    pub(crate) fn take_unshown(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unshown)
    }

    /// Adds the lines `text` to `to`, and a notice for each thing that goes
    /// wrong. A cut or a gap of [`LOG_FILE`] gives no notice, because
    /// [`LogFile::write_whole`] marks it in that log.
    fn add(&mut self, to: TextLog, step: u64, text: &str) {
        let log = match to {
            TextLog::Own => &mut self.own,
            TextLog::Timeline => &mut self.timeline,
            TextLog::Memory => {
                let created = || LogFile::create(&self.run, MEMORY_FILE, self.limits);
                let memory = self.memory.get_or_insert_with(|| {
                    created().map_err(|error| {
                        self.notices.push_back(Notice {
                            text: refusal(MEMORY_FILE, &error),
                            in_timeline: true,
                            is_shown: true,
                            is_marker: false,
                        });
                    })
                });
                let Ok(memory) = memory else { return };
                memory
            }
        };
        let (was_cut, old_gap) = (log.is_cut(), log.gap());
        let written = log.write_whole(step, text, self.warns);
        let name = log.name;
        if to != TextLog::Own {
            let cut = (log.is_cut() && !was_cut).then(|| cut_text(name, log.limits.start));
            let gap = log.gap().filter(|gap| Some(*gap) != old_gap);
            let notice = |text, is_marker| Notice {
                text,
                in_timeline: false,
                is_shown: false,
                is_marker,
            };
            self.notices.extend(cut.map(|text| notice(text, false)));
            self.notices
                .extend(gap.map(|gap| notice(gap.text(name), true)));
        }
        if let Err(error) = written {
            self.notices.push_back(Notice {
                text: refusal(name, &error),
                in_timeline: true,
                is_shown: true,
                is_marker: false,
            });
        }
    }

    /// Writes the notices, also the ones about these writes. The loop ends,
    /// because no log gets a notice about its own cut, and each log reports a
    /// refusal one time.
    fn write_notices(&mut self, step: u64) {
        while let Some(notice) = self.notices.pop_front() {
            if self.warns || notice.is_marker {
                let line = record(Some(step), Level::Warn, &notice.text);
                self.add(TextLog::Own, step, &line);
                if notice.in_timeline {
                    self.add(TextLog::Timeline, step, &line);
                }
            }
            if notice.is_shown {
                self.unshown.push(notice.text);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/files_tests.rs"]
mod tests;
