//! Every verb, for any front end: the standalone `runner_ps3` binary,
//! or another command line that links this library.
//!
//! [`execute`] takes the parsed command, the [`Context`] its front end
//! resolved, and the console, sleep and clock to use. It returns a
//! [`Report`] and prints nothing. Every remedy the runner names starts
//! with [`Context::invocation`], so a remedy names the front end that
//! ran the verb.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cellgov_observation::console_profile::{ConsoleProfiles, LoadLimits};
use cellgov_observation::hardware_capture::{ConsoleFacts, LoadReading};
use cellgov_observation::manifest::{self, ConsoleManifest};
use cellgov_observation::micro_suite::{EntryKind, MicroSuite, SuiteEntry};
use serde::{Deserialize, Serialize};

use crate::capture::{self, CapturePlan};
use crate::captured::CapturedLv1Pages;
use crate::cli::{Command, Verb};
use crate::console::{self, StatusReport};
use crate::deploy::{self, Package};
use crate::error::{write_local, RunnerPs3Error};
use crate::lease::{self, Lease, LeaseError};
use crate::ledger::{self, LedgerError, Lv1RamBound, StopList};
use crate::load::{self, Interlock};
use crate::peek::{self, Space, PAGE};
use crate::queue::{self, Queue, Turn};
use crate::run::{self, ConsoleOps, Reclaim, Target, WebmanConsole};
use crate::transcript::Transcript;
use crate::transport::{Endpoint, TransportError};

/// The reads of the status page before the runner marks the console
/// down.
const HEALTH_TRIES: u32 = 3;

/// The wait between two reads of a status page that did not answer.
const HEALTH_PAUSE: Duration = Duration::from_secs(2);

/// What a front end resolves before a verb runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    /// The value of [`crate::env::HOST`], when set.
    pub host_env: Option<String>,
    /// The value of [`crate::env::PROFILE`], when set.
    pub profile_env: Option<String>,
    /// The directory every runner on this machine keeps its hot markers
    /// in.
    pub marker_dir: PathBuf,
    /// The user and machine running the front end, as `user@machine`; a
    /// lease names them to every other runner.
    pub who: String,
    /// The workspace root; the tracked profiles file under it is the
    /// default when `--profiles` is absent.
    pub workspace_root: PathBuf,
    /// The words that run this front end, such as `runner_ps3`. Every
    /// remedy the runner names starts with them.
    pub invocation: String,
    /// The host-wide queue every verb that talks to the console waits
    /// in.
    pub queue: Queue,
    /// The process's command line. The queue shows it, with the console's
    /// host masked, to every runner that waits behind this one.
    pub command_line: Vec<String>,
}

impl Context {
    /// The context of a front end that runs on this machine:
    /// - the two variables and the lease holder from the environment;
    /// - the host-wide marker directory and queue;
    /// - the process's own command line.
    ///
    /// A variable that is not valid UTF-8 reads as unset.
    pub fn from_env(workspace_root: PathBuf, invocation: &str) -> Self {
        Self::from_vars(
            workspace_root,
            invocation,
            env_var,
            std::env::args_os()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect(),
        )
    }

    /// [`Context::from_env`] with the variables `var` reads and the
    /// command line given.
    fn from_vars(
        workspace_root: PathBuf,
        invocation: &str,
        var: impl Fn(&str) -> Option<String>,
        command_line: Vec<String>,
    ) -> Self {
        Self {
            host_env: var(crate::env::HOST),
            profile_env: var(crate::env::PROFILE),
            marker_dir: load::default_marker_dir(),
            who: crate::env::who(&var),
            workspace_root,
            invocation: invocation.to_string(),
            queue: Queue::host_wide(),
            command_line,
        }
    }
}

fn env_var(name: &str) -> Option<String> {
    std::env::var_os(name).and_then(|value| value.into_string().ok())
}

/// A capture the runner wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureReport {
    /// The capture's identifier.
    pub capture_id: String,
    /// The directory it went to.
    pub out: PathBuf,
    /// Why it replaced a committed capture; `None` for a first capture.
    pub replaced: Option<String>,
}

/// What a verb produced. Its JSON form ([`Report::json`]) carries each
/// variant's fields with no tag: `status` its facts, claim and verdict,
/// `capture` its capture and transcript, `unlock` its host and whether a
/// it removed a lease, and the other console verbs their transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Report {
    /// `unlock`: whether a lease on `host` was there to remove.
    Unlock {
        /// The console.
        host: String,
        /// Whether `unlock` found a lease file and removed it.
        removed: bool,
    },
    /// `convert`: the observation, and the file it went to.
    Convert {
        /// The observation as JSON.
        json: String,
        /// `--out`; `None` when the JSON is the report.
        out: Option<PathBuf>,
    },
    /// `peek`: the TSV of the words read, and the file it went to.
    Peek {
        /// The TSV.
        tsv: String,
        /// `--out`; `None` when the TSV is the report.
        out: Option<PathBuf>,
    },
    /// `status`: the facts, the claim and its verdict, and every other
    /// profile the console satisfies.
    Status(Box<StatusReport>),
    /// A verb that changes the console.
    Console {
        /// The capture, for a `capture` that wrote one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        capture: Option<CaptureReport>,
        /// Every request, reply and decision, redacted.
        transcript: Vec<String>,
    },
}

impl Report {
    /// The report as lines of text, in order.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Self::Unlock {
                host,
                removed: true,
            } => vec![format!("removed the lease on {host}")],
            Self::Unlock {
                host,
                removed: false,
            } => vec![format!("no lease on {host}")],
            Self::Convert { json, out: None } => vec![json.clone()],
            Self::Convert { out: Some(_), .. } | Self::Peek { out: Some(_), .. } => Vec::new(),
            Self::Peek { tsv, out: None } => tsv.lines().map(str::to_string).collect(),
            Self::Status(report) => report.lines(),
            Self::Console {
                capture,
                transcript,
            } => capture
                .iter()
                .map(|c| format!("{} -> {}", c.capture_id, c.out.display()))
                .chain(transcript.iter().cloned())
                .collect(),
        }
    }

    /// The report as a front end prints it: its lines, or under `json`
    /// its JSON as one block.
    ///
    /// # Errors
    ///
    /// [`RunnerPs3Error::Serialize`] when the JSON form does not
    /// serialize.
    pub fn render(&self, json: bool) -> Result<Vec<String>, RunnerPs3Error> {
        if json {
            Ok(vec![self.json()?])
        } else {
            Ok(self.lines())
        }
    }

    /// The report as JSON: `convert`'s observation as it stands, and
    /// every other report as its fields.
    ///
    /// # Errors
    ///
    /// [`RunnerPs3Error::Serialize`] when the report does not serialize.
    pub fn json(&self) -> Result<String, RunnerPs3Error> {
        match self {
            Self::Convert { json, .. } => Ok(json.clone()),
            report => Ok(serde_json::to_string_pretty(report)?),
        }
    }
}

/// A verb that failed, with what it produced before the failure.
#[derive(Debug)]
pub struct Failure {
    /// Why the verb failed; its class is the exit code.
    pub error: RunnerPs3Error,
    /// `status`'s lines before a claim the console fails, or the
    /// transcript of a verb that changes the console.
    pub report: Option<Report>,
    /// The lease, when its release also failed after `error`. The
    /// operator clears it with `unlock`.
    pub lease: Option<LeaseError>,
}

impl From<RunnerPs3Error> for Box<Failure> {
    fn from(error: RunnerPs3Error) -> Self {
        Box::new(Failure {
            error,
            report: None,
            lease: None,
        })
    }
}

/// Run `command`'s verb with these callbacks:
///
/// - `connect` opens the console a host names, and runs at most once;
/// - `sleep` waits between polls and between looks at the console queue;
/// - `now` stamps a capture;
/// - `may_reclaim` answers whether `--reclaim` may empty an occupied
///   game directory, shown the directory and what it holds.
///
/// Every verb but `convert` loads the crash ledger's stop list and
/// waits for its turn in [`Context::queue`] before it sends a request.
///
/// # Errors
///
/// A [`Failure`] carrying the verb's [`RunnerPs3Error`], and whatever
/// the verb produced before it.
pub fn execute<C: ConsoleOps>(
    command: &Command,
    context: &Context,
    connect: impl FnOnce(&str) -> C,
    sleep: &mut dyn FnMut(Duration),
    now: &mut dyn FnMut() -> Result<String, RunnerPs3Error>,
    may_reclaim: &mut dyn FnMut(&Reclaim) -> Result<bool, RunnerPs3Error>,
) -> Result<Report, Box<Failure>> {
    match command.verb()? {
        Verb::Unlock => Ok(unlock(command, context, connect, sleep)?),
        Verb::Peek => Ok(peek(command, context, connect, sleep)?),
        Verb::Convert => Ok(convert(command, context)?),
        verb => on_console(verb, command, context, connect, sleep, now, may_reclaim),
    }
}

/// [`execute`] against the real console over webMAN, the host's sleep and
/// the host clock.
///
/// # Errors
///
/// The [`Failure`] that [`execute`] returns.
pub fn execute_live(
    command: &Command,
    context: &Context,
    may_reclaim: &mut dyn FnMut(&Reclaim) -> Result<bool, RunnerPs3Error>,
) -> Result<Report, Box<Failure>> {
    execute(
        command,
        context,
        |host| WebmanConsole::new(Endpoint::new(host)),
        &mut std::thread::sleep,
        &mut crate::provenance::now_rfc3339,
        may_reclaim,
    )
}

/// Wait for this runner's turn in the host-wide queue, then read the
/// console's status page. When the page does not answer
/// [`HEALTH_TRIES`] reads, the runner marks the console down, so every
/// waiter stops waiting.
///
/// # Errors
///
/// [`RunnerPs3Error::Queue`] when the turn does not come or the console
/// is down, and any other failure of the status page.
fn take_console<C: ConsoleOps>(
    context: &Context,
    host: &str,
    console: &mut C,
    sleep: &mut dyn FnMut(Duration),
    transcript: &mut Transcript,
) -> Result<(Turn, String), RunnerPs3Error> {
    let holder = queue::holder_text(
        &context.who,
        &queue::masked_command_line(&context.command_line, host),
    );
    let turn = context.queue.join(&holder, sleep)?;
    let mut tries_left = HEALTH_TRIES;
    loop {
        tries_left -= 1;
        match load::status_page(console, transcript) {
            Ok(html) => {
                turn.console_up()?;
                return Ok((turn, html));
            }
            Err(RunnerPs3Error::Transport(
                silent @ (TransportError::Unreachable { .. } | TransportError::Io { .. }),
            )) => {
                let cause = unanswered(&silent, host);
                if tries_left == 0 {
                    return Err(turn.console_down(&cause).into());
                }
                transcript.decision(format!("{cause}; reading it again"));
                sleep(HEALTH_PAUSE);
            }
            Err(other) => return Err(other),
        }
    }
}

/// What a status page that did not answer says, with the console's
/// `host` masked: the queue's files never hold it.
fn unanswered(error: &TransportError, host: &str) -> String {
    let text = match error {
        TransportError::Unreachable {
            operation, source, ..
        } => format!("the status page did not answer: {operation} the console: {source}"),
        TransportError::Io { operation, source } => {
            format!("the status page did not answer: {operation}: {source}")
        }
        other => format!("the status page did not answer: {other}"),
    };
    match host.trim() {
        "" => text,
        host => text.replace(host, "<host>"),
    }
}

/// `unlock`: take the queue, then remove the console's lease whoever
/// holds it.
fn unlock<C: ConsoleOps>(
    command: &Command,
    context: &Context,
    connect: impl FnOnce(&str) -> C,
    sleep: &mut dyn FnMut(Duration),
) -> Result<Report, RunnerPs3Error> {
    let host = command.host(context.host_env.as_deref())?;
    StopList::load(&context.workspace_root)?;
    let mut console = connect(&host);
    let mut transcript = Transcript::for_host(&host);
    let (turn, _page) = take_console(context, &host, &mut console, sleep, &mut transcript)?;
    let removed = lease::unlock(&mut console, &mut transcript);
    console.end_session(&mut transcript);
    drop(turn);
    Ok(Report::Unlock {
        host,
        removed: removed?,
    })
}

/// `peek`: refuse a page the stop list lists, or an lv1 page that
/// [`ledger::admit_lv1`] does not admit, take the queue, then read the
/// plan's pages and write their words as TSV.
fn peek<C: ConsoleOps>(
    command: &Command,
    context: &Context,
    connect: impl FnOnce(&str) -> C,
    sleep: &mut dyn FnMut(Duration),
) -> Result<Report, RunnerPs3Error> {
    let host = command.host(context.host_env.as_deref())?;
    let plan = command.peek_plan()?;
    let stop_list = StopList::load(&context.workspace_root)?;
    // The bound applies only to lv1, so a malformed record refuses no lv2 peek.
    let lv1 = match plan.space() {
        Space::Lv1 => Some(load_lv1_gate(&context.workspace_root)?),
        Space::Lv2 => None,
    };
    for page in plan.pages() {
        let last = page + (PAGE - 1);
        stop_list.admit(plan.space(), page, last)?;
        if let Some((bound, captured)) = &lv1 {
            ledger::admit_lv1(bound.as_ref(), captured, page, last)?;
        }
    }
    let mut console = connect(&host);
    let mut transcript = Transcript::for_host(&host);
    let (turn, _page) = take_console(context, &host, &mut console, sleep, &mut transcript)?;
    let rows = peek::read(&mut console, &plan, &mut transcript);
    console.end_session(&mut transcript);
    drop(turn);
    let tsv = peek::render_tsv(plan.width(), &rows?);
    if let Some(out) = &command.out {
        write_local(out, tsv.as_bytes())?;
    }
    Ok(Report::Peek {
        tsv,
        out: command.out.clone(),
    })
}

/// The records that [`ledger::admit_lv1`] reads: the recorded end of lv1
/// RAM, and the pages of the committed lv1 captures.
fn load_lv1_gate(
    workspace_root: &Path,
) -> Result<(Option<Lv1RamBound>, CapturedLv1Pages), LedgerError> {
    let bound = Lv1RamBound::load(workspace_root)?;
    // The captured pages admit a page only while no bound exists.
    let captured = match bound {
        Some(_) => CapturedLv1Pages::default(),
        None => CapturedLv1Pages::load(workspace_root)?,
    };
    Ok((bound, captured))
}

fn claimed_profile(command: &Command, context: &Context) -> Result<String, RunnerPs3Error> {
    console::claimed_profile(command.profile.as_deref(), context.profile_env.as_deref())
}

fn load_profiles(command: &Command, context: &Context) -> Result<ConsoleProfiles, RunnerPs3Error> {
    Ok(ConsoleProfiles::load(
        &command.profiles_path(&context.workspace_root),
    )?)
}

fn convert(command: &Command, context: &Context) -> Result<Report, RunnerPs3Error> {
    let claimed = claimed_profile(command, context)?;
    let observation = capture::convert(
        command.frame()?,
        command.manifest()?,
        &load_profiles(command, context)?,
        &claimed,
    )?;
    let json = capture::observation_json(&observation)?;
    if let Some(path) = &command.out {
        write_local(path, json.as_bytes())?;
    }
    Ok(Report::Convert {
        json,
        out: command.out.clone(),
    })
}

/// What a verb that changes the console does, with the inputs only it
/// needs.
enum Action {
    Deploy,
    Run,
    Fetch { out: PathBuf },
    Cleanup,
    Capture { harness_revision: String },
}

/// A verb that changes the console, with every local input it needs.
/// The runner resolves these before it sends a request, so a missing
/// or unreadable input is a usage error whatever the console's state.
struct Job {
    action: Action,
    manifest_path: PathBuf,
    entry: SuiteEntry,
    manifest: ConsoleManifest,
}

impl Job {
    /// The job for `verb`, or `None` for a verb that changes nothing on
    /// the console.
    fn of(
        verb: Verb,
        command: &Command,
        workspace_root: &Path,
    ) -> Result<Option<Self>, RunnerPs3Error> {
        let action = match verb {
            Verb::Status | Verb::Convert | Verb::Unlock | Verb::Peek => return Ok(None),
            Verb::Deploy => Action::Deploy,
            Verb::Run => Action::Run,
            Verb::Fetch => Action::Fetch {
                out: command
                    .out
                    .clone()
                    .ok_or_else(|| RunnerPs3Error::Usage("--out is required".to_string()))?,
            },
            Verb::Cleanup => Action::Cleanup,
            Verb::Capture => Action::Capture {
                harness_revision: command.harness_revision.clone().ok_or_else(|| {
                    RunnerPs3Error::Usage(
                        "--harness-revision is required: the runner cannot read git".to_string(),
                    )
                })?,
            },
        };
        let (entry, manifest) = named_test(command, workspace_root)?;
        Ok(Some(Self {
            action,
            manifest_path: entry.manifest_path(),
            entry,
            manifest,
        }))
    }
}

/// The microtest a console verb names, and the manifest the runner
/// reads for it: `--case`, an ID in the suite under `workspace_root`,
/// or `--manifest`, a microtest manifest that declares no family.
///
/// # Errors
///
/// - [`RunnerPs3Error::Usage`] when the command names the test both ways
///   or neither.
/// - [`RunnerPs3Error::Usage`] when `--case` names a peek capture.
/// - [`RunnerPs3Error::Usage`] when `--manifest` names a family or a file
///   not named `manifest.toml`.
/// - A suite or manifest error when the test is not found or does not
///   load.
pub fn named_test(
    command: &Command,
    workspace_root: &Path,
) -> Result<(SuiteEntry, ConsoleManifest), RunnerPs3Error> {
    let Some(case) = &command.case else {
        let manifest_path = command
            .manifest
            .as_deref()
            .ok_or_else(|| RunnerPs3Error::Usage("--manifest or --case is required".to_string()))?;
        let manifest = manifest::load_console(manifest_path)?;
        let entry = deploy::manifest_entry(manifest_path, &manifest)?;
        return Ok((entry, manifest));
    };
    if command.manifest.is_some() {
        return Err(RunnerPs3Error::Usage(
            "--manifest and --case both name the test; pass one".to_string(),
        ));
    }
    let entry = MicroSuite::at(workspace_root).entry(case)?;
    // A peek capture holds no manifest, so its manifest read would fail
    // with an I/O error that names neither the ID nor the file.
    if entry.kind != EntryKind::Microtest {
        return Err(RunnerPs3Error::Usage(format!(
            "--case {case} names the peek capture {}, which holds no microtest",
            entry.dir.display()
        )));
    }
    let manifest = manifest::load_console_entry(&entry)?;
    Ok((entry, manifest))
}

/// `word`, quoted when a shell would split it.
fn shell_word(word: &str) -> String {
    if word.is_empty() || word.contains(|c: char| c.is_whitespace() || c == '"') {
        format!("{word:?}")
    } else {
        word.to_string()
    }
}

/// The `verb` line a refusal names, with every identity flag the verb
/// requires and, when `names_test`, the test as the command named it,
/// run through `invocation`.
fn verb_line(
    invocation: &str,
    verb: Verb,
    host: &str,
    claimed: &str,
    command: &Command,
    names_test: bool,
) -> String {
    let mut words = vec![
        verb.name().to_string(),
        "--host".to_string(),
        host.to_string(),
        "--profile".to_string(),
        claimed.to_string(),
    ];
    if let Some(profiles) = &command.profiles {
        words.push("--profiles".to_string());
        words.push(profiles.display().to_string());
    }
    if let Some(model) = &command.model {
        words.push("--model".to_string());
        words.push(model.clone());
    }
    if let Some(cfw) = &command.cfw {
        words.push("--cfw".to_string());
        words.push(cfw.clone());
    }
    if let Some(attached) = command.debugger {
        words.push("--debugger".to_string());
        words.push(if attached { "attached" } else { "none" }.to_string());
    }
    if names_test {
        if let Some(case) = &command.case {
            words.push("--case".to_string());
            words.push(case.clone());
        } else if let Some(manifest_path) = &command.manifest {
            words.push("--manifest".to_string());
            words.push(manifest_path.display().to_string());
        }
    }
    std::iter::once(invocation.to_string())
        .chain(words.iter().map(|word| shell_word(word)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Every verb that talks to the console, in these steps:
///
/// 1. wait for the queue;
/// 2. identify the console and check the claim;
/// 3. hold any verb but `cleanup` to the load interlock;
/// 4. take the lease for any verb that changes the console.
fn on_console<C: ConsoleOps>(
    verb: Verb,
    command: &Command,
    context: &Context,
    connect: impl FnOnce(&str) -> C,
    sleep: &mut dyn FnMut(Duration),
    now: &mut dyn FnMut() -> Result<String, RunnerPs3Error>,
    may_reclaim: &mut dyn FnMut(&Reclaim) -> Result<bool, RunnerPs3Error>,
) -> Result<Report, Box<Failure>> {
    let host = command.host(context.host_env.as_deref())?;
    let claimed = claimed_profile(command, context)?;
    let profiles = load_profiles(command, context)?;
    let job = Job::of(verb, command, &context.workspace_root)?;
    // A probe that would send a passive-only call is refused before the
    // runner reads the status page or takes the lease.
    if let Some(job) = &job {
        if matches!(job.action, Action::Deploy | Action::Capture { .. }) {
            deploy::admit(&Package::of(&job.entry, &job.manifest))?;
        }
    }
    StopList::load(&context.workspace_root).map_err(RunnerPs3Error::from)?;
    let session = Session {
        command,
        context,
        host: &host,
        claimed: &claimed,
    };
    let mut webman = connect(&host);
    let mut transcript = Transcript::for_host(&host);
    let (turn, html) = take_console(context, &host, &mut webman, sleep, &mut transcript)?;
    let Some(job) = job else {
        return status_only(&session, &profiles, &html);
    };
    let mut facts = console::establish(
        &html,
        &command.operator(),
        &profiles,
        &claimed,
        &mut transcript,
    )?;
    let Job {
        action,
        manifest_path,
        entry,
        manifest,
    } = job;
    let manifest_path = manifest_path.as_path();
    refuse_not_portable(&action, &manifest, manifest_path)?;
    if let Some(reading) = admit_load(
        &action,
        &session,
        profiles.load,
        &mut webman,
        &html,
        sleep,
        &mut transcript,
    )? {
        facts.load_at_start = Some(reading);
    }
    refuse_unless_at_xmb(&action, &html)?;
    let lease = match Lease::acquire(
        &mut webman,
        &host,
        &lease::holder_text(&context.who, &manifest.test.name, &context.invocation),
        &context.invocation,
        &mut transcript,
    ) {
        Ok(lease) => lease,
        Err(refused) => {
            webman.end_session(&mut transcript);
            return Err(RunnerPs3Error::from(refused).into());
        }
    };
    let site = Site {
        session: &session,
        entry: &entry,
        manifest: &manifest,
        target: Target::of(&manifest),
        clear_with: session.verb_line(Verb::Cleanup, true),
        facts: &facts,
    };
    let result = dispatch(
        action,
        site,
        &mut webman,
        sleep,
        now,
        may_reclaim,
        &mut transcript,
    );
    let outcome = finish(lease, result, &mut webman, transcript);
    drop(turn);
    outcome
}

/// What every step of a console verb names: the command, the front
/// end, and the console and profile the operator gave.
struct Session<'a> {
    command: &'a Command,
    context: &'a Context,
    host: &'a str,
    claimed: &'a str,
}

impl Session<'_> {
    /// The [`verb_line`] for `verb` on this session's console.
    fn verb_line(&self, verb: Verb, names_test: bool) -> String {
        verb_line(
            &self.context.invocation,
            verb,
            self.host,
            self.claimed,
            self.command,
            names_test,
        )
    }
}

/// `status`: the facts, the load and the claim's verdict. A claim the
/// console fails is a failure that still carries the report.
fn status_only(
    session: &Session<'_>,
    profiles: &ConsoleProfiles,
    html: &str,
) -> Result<Report, Box<Failure>> {
    let facts = console::identify(
        &console::parse_status_page(html),
        &session.command.operator(),
        session.claimed,
    )
    .map_err(RunnerPs3Error::from)?;
    let load = load::parse_load(html);
    let thermal = match load.reading() {
        Ok(reading) => Some(load::assess(
            reading,
            &profiles.load,
            &session.context.marker_dir,
            session.host,
        )?),
        Err(_) => None,
    };
    let (status, verdict) =
        console::status_report(&facts, profiles, session.claimed, load, thermal)
            .map_err(RunnerPs3Error::from)?;
    let report = Report::Status(Box::new(status));
    match verdict {
        Ok(()) => Ok(report),
        Err(mismatch) => Err(Box::new(Failure {
            error: mismatch.into(),
            report: Some(report),
            lease: None,
        })),
    }
}

/// Refuse a deploy, run or capture of a test its manifest calls not
/// portable: it cannot run on the console as written, and one of them
/// hangs it outright.
fn refuse_not_portable(
    action: &Action,
    manifest: &ConsoleManifest,
    manifest_path: &Path,
) -> Result<(), RunnerPs3Error> {
    if !matches!(
        action,
        Action::Deploy | Action::Run | Action::Capture { .. }
    ) || manifest.ps3.portable
    {
        return Ok(());
    }
    Err(RunnerPs3Error::Refused {
        reason: format!(
            "{} is not portable: {}",
            manifest.test.name,
            manifest
                .ps3
                .not_portable_reason
                .as_deref()
                .unwrap_or("its manifest gives no reason")
        ),
        clear_with: format!(
            "make the test portable and set [ps3] portable = true in {}",
            manifest_path.display()
        ),
    })
}

/// Hold every verb but `cleanup` to the load interlock; for a capture,
/// returns the load the capture starts from.
fn admit_load<C: ConsoleOps>(
    action: &Action,
    session: &Session<'_>,
    limits: LoadLimits,
    webman: &mut C,
    html: &str,
    sleep: &mut dyn FnMut(Duration),
    transcript: &mut Transcript,
) -> Result<Option<LoadReading>, RunnerPs3Error> {
    if matches!(action, Action::Cleanup) {
        return Ok(None);
    }
    let interlock = Interlock {
        limits,
        marker_dir: &session.context.marker_dir,
        host: session.host,
        wait_cool: session.command.wait_cool,
        needs_space: matches!(action, Action::Deploy | Action::Capture { .. }),
        poll_with: session.verb_line(Verb::Status, false),
    };
    let reading = load::admit(webman, html, &interlock, sleep, transcript)?;
    Ok(matches!(action, Action::Capture { .. }).then_some(reading))
}

/// Refuse a run or capture unless the console is at the XMB: a start
/// lands on whatever runs, so a title left running by an earlier test
/// would take the start, and its exit would read as this test's.
fn refuse_unless_at_xmb(action: &Action, html: &str) -> Result<(), RunnerPs3Error> {
    if matches!(action, Action::Run | Action::Capture { .. }) && console::at_xmb(html) != Some(true)
    {
        return Err(RunnerPs3Error::Refused {
            reason: "the status page does not show the console at the XMB, so a title still runs"
                .to_string(),
            clear_with: "exit the title (webMAN /xmb.ps3$exit, or the controller)".to_string(),
        });
    }
    Ok(())
}

/// What a console verb's action reads once the lease is held.
struct Site<'a> {
    session: &'a Session<'a>,
    /// The microtest: its directory, ID and build directory.
    entry: &'a SuiteEntry,
    manifest: &'a ConsoleManifest,
    target: Target,
    /// The `cleanup` line a refusal names.
    clear_with: String,
    facts: &'a ConsoleFacts,
}

impl Site<'_> {
    /// The commands that replace whatever the game directory holds with
    /// this test: `cleanup`, then `deploy`.
    fn redeploy_with(&self) -> String {
        format!(
            "{}, then {}",
            self.clear_with,
            self.session.verb_line(Verb::Deploy, true)
        )
    }
}

/// Run `action` under the lease; returns the capture a `capture` wrote.
fn dispatch<C: ConsoleOps>(
    action: Action,
    site: Site<'_>,
    webman: &mut C,
    sleep: &mut dyn FnMut(Duration),
    now: &mut dyn FnMut() -> Result<String, RunnerPs3Error>,
    may_reclaim: &mut dyn FnMut(&Reclaim) -> Result<bool, RunnerPs3Error>,
    transcript: &mut Transcript,
) -> Result<Option<CaptureReport>, RunnerPs3Error> {
    let command = site.session.command;
    let target = &site.target;
    let timeout_ms = site.manifest.ps3.timeout_ms;
    match action {
        Action::Deploy => {
            let package = Package::of(site.entry, site.manifest);
            run::preflight(
                webman,
                target,
                command.reclaim,
                may_reclaim,
                &site.clear_with,
                transcript,
            )?;
            deploy::deploy(webman, target, &package, transcript)?;
            Ok(None)
        }
        Action::Run => {
            run::require_deployed(
                webman,
                target,
                &site.manifest.test.name,
                &site.redeploy_with(),
                transcript,
            )?;
            run::clear_stale_result(webman, target, &site.clear_with, transcript)?;
            run::start_and_wait(
                webman,
                target,
                timeout_ms,
                command.poll_ms(),
                sleep,
                transcript,
            )?;
            Ok(None)
        }
        Action::Fetch { out } => {
            run::require_deployed(
                webman,
                target,
                &site.manifest.test.name,
                &site.redeploy_with(),
                transcript,
            )?;
            let mut bytes = run::fetch_result(webman, target, timeout_ms, transcript)?;
            capture::blank_identity(&mut bytes, site.manifest)?;
            write_local(&out, &bytes)?;
            Ok(None)
        }
        Action::Cleanup => {
            run::cleanup(webman, target, transcript)?;
            Ok(None)
        }
        Action::Capture { harness_revision } => {
            let out = command
                .out
                .clone()
                .unwrap_or_else(|| site.entry.capture_dir(site.session.claimed));
            let plan = CapturePlan {
                entry: site.entry.clone(),
                manifest: site.manifest.clone(),
                out,
                harness_revision,
                poll_ms: command.poll_ms(),
                reclaim: command.reclaim,
                keep_deployed: command.keep_deployed,
                recapture_reason: command.reason.clone(),
                clear_with: site.clear_with,
            };
            let record = capture::capture(
                webman,
                &plan,
                site.facts,
                sleep,
                now,
                may_reclaim,
                transcript,
            )?;
            Ok(Some(CaptureReport {
                capture_id: record.capture_id,
                out: plan.out,
                replaced: plan.recapture_reason,
            }))
        }
    }
}

/// Release the lease, end the session, and fold the verb's result and
/// the release into the report or the failure.
fn finish<C: ConsoleOps>(
    lease: Lease,
    result: Result<Option<CaptureReport>, RunnerPs3Error>,
    webman: &mut C,
    mut transcript: Transcript,
) -> Result<Report, Box<Failure>> {
    let (capture, failed) = match result {
        Ok(capture) => (capture, None),
        Err(error) => (None, Some(error)),
    };
    let released = lease.release(webman, &mut transcript);
    webman.end_session(&mut transcript);
    let report = Report::Console {
        capture,
        transcript: transcript.lines().to_vec(),
    };
    let (error, lease) = match (failed, released) {
        (None, Ok(())) => return Ok(report),
        (None, Err(lease_error)) => (lease_error.into(), None),
        (Some(error), Ok(())) => (error, None),
        // The verb's failure is the exit class; the lease failure still
        // reaches the operator, who clears it with `unlock`.
        (Some(error), Err(lease_error)) => (error, Some(lease_error)),
    };
    Err(Box::new(Failure {
        error,
        report: Some(report),
        lease,
    }))
}

#[cfg(test)]
#[path = "tests/verbs_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/report_json_tests.rs"]
mod report_json_tests;

#[cfg(test)]
#[path = "tests/context_from_env_tests.rs"]
mod context_from_env_tests;
