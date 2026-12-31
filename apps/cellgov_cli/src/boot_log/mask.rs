//! Masks host paths, the name of the user and console identifiers in the text
//! that enters a log or a JSON document of a command.
//!
//! A path below a known directory keeps the part below it. Any other
//! absolute host path, and a relative path that leaves the working directory,
//! keep only the last name. The text of a line does not say where a path
//! with a space ends, so a mask can also take words that follow a path.
//!
//! A mask hides the name of the user last, in each place where it is a whole
//! word. That rule does not look at the path around the name.

use std::path::{Component, Path, PathBuf};

use cellgov_boot::{guest_bytes, message_parts, MessagePart};
use cellgov_compare::ConsoleIdentityOverride;
use runner_ps3::transcript::{redact_identifiers, MASKED_HOST, MASKED_ID, MASKED_MAC};

/// What stands for the program's own path.
const PROGRAM: &str = "cellgov";
/// What stands for the directory that encloses the PS3 VFS root.
pub(super) const VFS: &str = "<vfs>";
/// What stands for the working directory.
pub(super) const CWD: &str = "<cwd>";
/// What stands for the temporary directory.
pub(super) const TMP: &str = "<tmp>";
/// What stands for the directories of a path below no known directory.
pub(super) const OTHER: &str = "<path>";
pub(super) const HOME: &str = "<home>";
/// What stands for the name of the user outside of a known directory.
pub(super) const USER: &str = "<user>";
/// What stands for a console identity from the command line.
pub(super) const IDENTITY: &str = "<console-identity>";
/// What stands for a number, or a row of numbers, that can be an identifier.
pub(super) const HEX: &str = "<hex>";
const IDENTITY_FLAG: &str = "--console-identity";
/// The marks that can stand directly before a path.
const OPENS_WORD: &str = "\"'`=([{<,;:|";

/// How a path starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `C:\`, with the letter in lower case.
    Drive(char),
    /// `\\server\share`, or a device path.
    Share,
    /// One separator: a Unix path, or a path on the current drive.
    Rooted,
    /// A name of a path from the working directory.
    Relative,
}

/// The start of a path in a text.
#[derive(Debug, Clone, Copy)]
struct Opening {
    kind: Kind,
    /// Where the separators before the first name are, or the first name of a
    /// relative path.
    names_at: usize,
}

/// A directory with a label, or a file that has one.
#[derive(Debug, Clone)]
struct Root {
    label: &'static str,
    kind: Kind,
    names: Vec<Vec<char>>,
}

/// A path in a text that is a [`Root`] or is below it.
struct Found<'a> {
    root: &'a Root,
    /// Where the names of the root end.
    at: usize,
    /// Where the path ends, if the text says so.
    end: Option<usize>,
}

/// The names of a path from one point on.
struct Names {
    names: Vec<String>,
    /// Whether a separator follows the last name.
    open: bool,
    end: usize,
}

impl Names {
    /// The path with only its last name, and where it ends.
    fn last_only(&self) -> (String, usize) {
        let last = self.names.last().map_or("", String::as_str);
        let open = if self.open && !last.is_empty() {
            "/"
        } else {
            ""
        };
        (format!("{OTHER}/{last}{open}"), self.end)
    }
}

/// What the log or the document of one process hides.
#[derive(Debug)]
pub(crate) struct Mask {
    roots: Vec<Root>,
    /// Each path that the command line, a variable or the title gives, and its
    /// directory. Their names are known, so a line does not have to mark where
    /// they end.
    given: Vec<Root>,
    identities: Vec<String>,
    /// The names of the user, the longest one first.
    users: Vec<Vec<char>>,
    /// Whether names ignore case and can have an 8.3 short form.
    windows: bool,
}

impl Mask {
    /// The mask for this process. `store` encloses the PS3 VFS root. `paths`
    /// are host paths that the command line does not have.
    pub(crate) fn of_process(store: &Path, paths: &[PathBuf]) -> Self {
        let home = std::env::home_dir();
        let cwd = std::env::current_dir().ok();
        let roots = directory_roots(store, home.as_deref(), cwd.as_deref());
        let args: Vec<String> = std::env::args_os().map(|arg| lossy(arg.as_ref())).collect();
        let given = given_paths(&args, paths);
        let users = account_names(home.as_deref());
        Self::new(&roots, &args, &given, &users, cfg!(windows))
    }

    /// A mask for the directories `roots`, each with its label, the console
    /// identities in `args`, the paths `given` and the names `users`. The first
    /// of two equal directories wins.
    fn new(
        roots: &[(&'static str, String)],
        args: &[String],
        given: &[String],
        users: &[String],
        windows: bool,
    ) -> Self {
        let mut mask = Self {
            roots: roots
                .iter()
                .filter_map(|(label, path)| Root::parse(label, path))
                .collect(),
            given: given
                .iter()
                // Below the root of a Unix host, the absolute form of
                // `dev_hdd0/a` is also a guest path.
                .filter(|path| !is_guest_path(path))
                .flat_map(|path| {
                    // `{:?}` puts a backslash before a quote in the path.
                    let quoted = path.contains('"').then(|| path.replace('"', "\\\""));
                    [Some(path.clone()), quoted]
                })
                .flatten()
                .filter_map(|path| Root::given(&path, windows))
                .flat_map(|path| [path.directory(), Some(path)])
                .flatten()
                .collect(),
            identities: identities(args),
            users: Vec::new(),
            windows,
        };
        mask.also_hide(users);
        mask
    }

    /// Masks each of `names` too, as the name of the user.
    pub(super) fn also_hide(&mut self, names: &[String]) {
        let names = names.iter().map(|name| name.trim().chars().collect());
        self.users
            .extend(names.filter(|name: &Vec<char>| !name.is_empty()));
        self.users.sort_by_key(|name| std::cmp::Reverse(name.len()));
    }

    /// `text` as the log holds it. It keeps the marks of
    /// [`cellgov_boot::guest_bytes`].
    pub(crate) fn line(&self, text: &str) -> String {
        let parts = message_parts(text).into_iter().map(|part| match part {
            MessagePart::Text(text) => self.unmarked(text),
            MessagePart::GuestBytes { count, shown } => guest_bytes(count, &self.unmarked(shown)),
        });
        parts.collect()
    }

    /// `text`, which has no marks, as the log holds it.
    fn unmarked(&self, text: &str) -> String {
        self.mask(text, false)
    }

    /// `text` with only its host paths and the identities of the command line
    /// masked. It can still have a name of the user outside of a path.
    pub(super) fn directories(&self, text: &str) -> String {
        self.paths_and_identities(text, false)
    }

    /// `path`, which is one path of the host, with its directories masked.
    ///
    /// A text can hold guest paths, so [`Self::line`] keeps some absolute
    /// paths. This keeps none.
    pub(crate) fn host_path(&self, path: &str) -> String {
        let masked = self.mask(path, true);
        let is_absolute = Path::new(&masked)
            .components()
            .any(|part| matches!(part, Component::Prefix(_) | Component::RootDir));
        if is_absolute {
            let last = last_name(&masked).unwrap_or_default();
            // `C:a` is the name `a` in the working directory of a drive.
            let name = match last.rsplit_once(':') {
                Some((_, name)) if cfg!(windows) => name,
                _ => last.as_str(),
            };
            format!("{OTHER}/{name}")
        } else {
            masked
        }
    }

    /// The command line `args` as the log holds it.
    pub(super) fn command(&self, args: impl Iterator<Item = String>) -> String {
        let args = args.skip(1).map(|arg| self.mask(&arg, true));
        std::iter::once(PROGRAM.to_string())
            .chain(args)
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// With `argument`, a path at the start of `text` or after a `=` goes to
    /// the end of `text`.
    fn mask(&self, text: &str, argument: bool) -> String {
        let masked = self.paths_and_identities(text, argument);
        self.user_names(&redact_identifiers(&masked))
    }

    fn paths_and_identities(&self, text: &str, argument: bool) -> String {
        let mut masked = self.paths(text, argument);
        for identity in &self.identities {
            masked = masked.replace(identity, IDENTITY);
        }
        masked
    }

    /// `text` with [`USER`] in place of each name of the user, except in the
    /// marks that stand for another text.
    pub(super) fn user_names(&self, text: &str) -> String {
        let roots = self.roots.iter().map(|root| root.label);
        let marks: Vec<&str> = roots
            .filter(|label| label.starts_with('<'))
            .chain([
                OTHER,
                HOME,
                IDENTITY,
                MASKED_ID,
                MASKED_MAC,
                MASKED_HOST,
                HEX,
            ])
            .collect();
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while at < chars.len() {
            let is_here = |mark: &&&str| {
                chars[at] == '<'
                    && mark
                        .chars()
                        .eq(chars[at..].iter().copied().take(mark.len()))
            };
            if let Some(mark) = marks.iter().find(is_here) {
                out.push_str(mark);
                at += mark.len();
            } else if let Some(end) = self.user_name_end(&chars, at) {
                out.push_str(USER);
                at = end;
            } else {
                out.push(chars[at]);
                at += 1;
            }
        }
        out
    }

    /// Where the name of the user ends, if it is at `at` as a whole word.
    fn user_name_end(&self, chars: &[char], at: usize) -> Option<usize> {
        if is_inside_word(chars, at) {
            return None;
        }
        self.users.iter().find_map(|name| {
            let end = self.name_match(chars, at, name, true)?;
            (!is_inside_word(chars, end)).then_some(end)
        })
    }

    fn paths(&self, text: &str, argument: bool) -> String {
        if !text.contains(['/', '\\']) {
            return text.to_string();
        }
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while at < chars.len() {
            match self.path(&chars, at, argument) {
                Some((masked, end)) => {
                    out.push_str(&masked);
                    at = end;
                }
                None => {
                    out.push(chars[at]);
                    at += 1;
                }
            }
        }
        out
    }

    /// The masked form and the end of the path at `start`, or `None` for a
    /// text that is no host path or stays as it is.
    fn path(&self, chars: &[char], start: usize, argument: bool) -> Option<(String, usize)> {
        let absolute = opening(chars, start);
        if absolute.is_none() && !starts_word(chars, start) {
            // The user's name can also follow a mark that opens no path.
            self.user_name_end(chars, start)?;
            return self.relative_path(chars, start, None);
        }
        let opening = absolute.unwrap_or_else(|| unmarked_opening(chars, start));
        let known = self.longest(&self.roots, chars, start, opening, argument);
        if let Some(Found { root, at, end }) = known {
            let below = names(chars, at, end);
            // A path that goes up again can leave the directory.
            if !below.names.iter().any(|name| name == "..") {
                let mut masked = root.label.to_string();
                for name in &below.names {
                    masked.push('/');
                    masked.push_str(name);
                }
                if below.open {
                    masked.push('/');
                }
                return Some((masked, below.end));
            }
        }
        let given = self.longest(&self.given, chars, start, opening, argument);
        if let Some(Found { root, at, end }) = given {
            let mut below = names(chars, at, end);
            let count = root.names.len() + below.names.len();
            // One name below the root of a host names no directory.
            if opening.kind != Kind::Rooted || count > 1 {
                if below.names.is_empty() {
                    below.names.extend(root.names.last().map(String::from_iter));
                }
                return Some(below.last_only());
            }
        }
        let end = known_end(chars, start, start, argument);
        if opening.kind == Kind::Relative || absolute.is_none() && known.is_none() {
            return self.relative_path(chars, start, end);
        }
        let all = names(chars, opening.names_at, end);
        let slash = chars[opening.names_at] == '/';
        let is_host_path = match opening.kind {
            Kind::Drive(_) => true,
            Kind::Share if !slash => true,
            _ if known.is_some() => true,
            _ if all.names.len() < 2 => false,
            // A guest path can start with two slashes.
            _ if slash => all.names.first().is_some_and(|name| !is_guest_root(name)),
            // A path on the current drive, or the escapes of a quoted text.
            _ => {
                let name = all.names.iter().find(|name| !starts_with_escape(name));
                self.windows && name.is_some_and(|name| !is_guest_root(name))
            }
        };
        is_host_path.then(|| all.last_only())
    }

    /// The masked form and the end of the relative path at `at`, if that path
    /// leaves the working directory. In an argument, a path that goes up but
    /// does not leave it comes back unchanged.
    fn relative_path(
        &self,
        chars: &[char],
        at: usize,
        end: Option<usize>,
    ) -> Option<(String, usize)> {
        // A name on a Unix host can hold a backslash.
        let separates = |c: char| c == '/' || self.windows && c == '\\';
        // A path after a mark in the first name has its own start.
        let ends_first = |c: &char| {
            separates(*c) || OPENS_WORD.contains(*c) || end.is_none() && c.is_whitespace()
        };
        // A path that starts at the second word of the user's name would leave
        // the first word in the log.
        let from = self.user_name_end(chars, at).unwrap_or(at);
        let first_end = from + chars[from..].iter().position(ends_first)?;
        if first_end == at || !separates(chars[first_end]) {
            return None;
        }
        let mut all = names(chars, first_end, end);
        all.names
            .insert(0, chars[at..first_end].iter().collect::<String>());
        if leaves_directory(all.names.iter().map(String::as_str)) {
            return Some(all.last_only());
        }
        // An argument is one path, so no word in it starts another one.
        let is_argument = end == Some(chars.len());
        let climbs = all.names.iter().any(|name| name == "..");
        (is_argument && climbs).then(|| (chars[at..all.end].iter().collect(), all.end))
    }

    /// The longest one of `roots` that encloses the path at `opening`. The text
    /// of the path starts at `start`.
    fn longest<'a>(
        &self,
        roots: &'a [Root],
        chars: &[char],
        start: usize,
        opening: Opening,
        argument: bool,
    ) -> Option<Found<'a>> {
        let mut longest: Option<Found<'a>> = None;
        for root in roots {
            let Some(at) = self.names_match(chars, opening, root) else {
                continue;
            };
            // A quote inside the names of the root does not close the path.
            let end = known_end(chars, start, at, argument);
            let is_longer = longest.as_ref().is_none_or(|found| at > found.at);
            if is_longer && ends_root(chars, at, end) {
                longest = Some(Found { root, at, end });
            }
        }
        // One name with no separator can be a word of the message.
        longest.filter(|found| {
            opening.kind != Kind::Relative
                || found.root.names.len() > 1
                || is_separator(chars.get(found.at))
        })
    }

    /// Where the names of `root` end, if the path at `opening` starts with them.
    fn names_match(&self, chars: &[char], opening: Opening, root: &Root) -> Option<usize> {
        // A guest path can have the same names as a path from the root of a drive.
        let looks_like_guest_path = || {
            let first = root.names.first().map(String::from_iter);
            first.is_some_and(|name| is_guest_root(&name.to_lowercase()))
        };
        let on_current_drive = opening.kind == Kind::Rooted
            && matches!(root.kind, Kind::Drive(_))
            && !looks_like_guest_path();
        if opening.kind != root.kind && !on_current_drive {
            return None;
        }
        let mut at = opening.names_at;
        for (index, name) in root.names.iter().enumerate() {
            if index > 0 || opening.kind != Kind::Relative {
                if !is_separator(chars.get(at)) {
                    return None;
                }
                at = separators_end(chars, at);
            }
            at = self.name_match(chars, at, name, self.windows)?;
        }
        Some(at)
    }

    /// Where `name` or its 8.3 short form ends, if it is at `at`.
    fn name_match(
        &self,
        chars: &[char],
        at: usize,
        name: &[char],
        any_case: bool,
    ) -> Option<usize> {
        let end = at + name.len();
        let same = chars.get(at..end).is_some_and(|text| {
            text.iter()
                .zip(name)
                .all(|(a, b)| a == b || any_case && a.to_lowercase().eq(b.to_lowercase()))
        });
        if same {
            return Some(end);
        }
        if !self.windows {
            return None;
        }
        let length = chars[at..]
            .iter()
            .position(|c| c.is_whitespace() || "/\\:\"<>|*?,;=)]}".contains(*c))
            .unwrap_or(chars.len() - at);
        let word: String = chars[at..at + length].iter().collect();
        let word = word.trim_end_matches(['.', '\'']);
        is_short_form(word, &name.iter().collect::<String>()).then(|| at + word.chars().count())
    }
}

impl Root {
    /// `None` for an empty path, and for the root of a drive, of a share or of
    /// a Unix host: the names below such a root are not CellGov's.
    fn parse(label: &'static str, path: &str) -> Option<Self> {
        let chars: Vec<char> = path.chars().collect();
        let Opening { kind, names_at } =
            opening(&chars, 0).unwrap_or_else(|| unmarked_opening(&chars, 0));
        // `path` is one path, so only a separator ends a name in it.
        let names: Vec<Vec<char>> = chars
            .get(names_at..)
            .unwrap_or_default()
            .split(|c| is_separator(Some(c)))
            .filter(|name| !name.is_empty())
            .map(<[char]>::to_vec)
            .collect();
        let root_names = match kind {
            // The server and the share.
            Kind::Share => 2,
            Kind::Drive(_) | Kind::Rooted | Kind::Relative => 0,
        };
        (names.len() > root_names).then_some(Self { label, kind, names })
    }

    /// The path `path` for [`Mask::given`], or `None` for a relative path
    /// that does not leave the working directory. Such a path is no secret.
    fn given(path: &str, windows: bool) -> Option<Self> {
        let root = Self::parse(OTHER, path)?;
        let names: Vec<String> = root.names.iter().map(String::from_iter).collect();
        // `C:a\b` starts at the working directory of the drive, which can
        // differ from the working directory of the process.
        let has_drive = windows
            && matches!(path.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
        let is_hidden = has_drive
            || root.kind != Kind::Relative
            || leaves_directory(names.iter().map(String::as_str));
        is_hidden.then_some(root)
    }

    /// The directory of the file `self`, if it has a name.
    fn directory(&self) -> Option<Self> {
        let mut directory = self.clone();
        directory.names.pop();
        (!directory.names.is_empty()).then_some(directory)
    }
}

/// Whether a relative path with these names goes above the directory where it
/// starts.
fn leaves_directory<'a>(names: impl Iterator<Item = &'a str>) -> bool {
    let mut depth = 0_i64;
    for name in names {
        depth += match name {
            "." => 0,
            ".." => -1,
            _ => 1,
        };
        if depth < 0 {
            return true;
        }
    }
    false
}

/// The absolute form of `path` and its canonical form, each if the host gives
/// it. The second one has no link and no 8.3 short name.
fn forms(path: &Path) -> Vec<PathBuf> {
    let forms = [std::path::absolute(path), std::fs::canonicalize(path)];
    forms.into_iter().flatten().collect()
}

fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The directories that a mask of this process knows, each with its label.
fn directory_roots(
    store: &Path,
    home: Option<&Path>,
    cwd: Option<&Path>,
) -> Vec<(&'static str, String)> {
    let temp = std::env::temp_dir();
    let program = std::env::current_exe().ok();
    let directories = [
        (VFS, Some(store)),
        (CWD, cwd),
        (TMP, Some(temp.as_path())),
        (HOME, home),
        (PROGRAM, program.as_deref()),
    ];
    // On Windows, no form in `forms` has the `..` parts of a path. A path
    // below the store starts with the store as the caller spelled it.
    let mut roots = Vec::from_iter(spelled_store(store).map(|path| (VFS, path)));
    for (label, directory) in directories {
        let forms = directory.into_iter().flat_map(forms);
        roots.extend(forms.map(|form| (label, lossy(&form))));
    }
    // A home directory below the working directory has a second name from
    // there.
    for home in home.into_iter().flat_map(forms) {
        for cwd in cwd.into_iter().flat_map(forms) {
            if let Ok(below) = home.strip_prefix(cwd) {
                roots.push((HOME, lossy(below)));
            }
        }
    }
    roots
}

/// The host paths that `args` and the `CELLGOV_` variables give, with `paths`
/// and each other form of all of these and of their directories.
fn given_paths(args: &[String], paths: &[PathBuf]) -> Vec<String> {
    let variables = std::env::vars_os()
        .filter(|(name, _)| name.to_string_lossy().starts_with("CELLGOV_"))
        .map(|(_, value)| lossy(value.as_ref()));
    let mut given = host_paths(args.iter().skip(1).cloned().chain(variables));
    given.extend(paths.iter().map(|path| lossy(path)));
    let other_forms: Vec<String> = given
        .iter()
        .flat_map(|path| Path::new(path).ancestors().take(2))
        .flat_map(forms)
        .map(|form| lossy(&form))
        .collect();
    given.extend(other_forms);
    given
}

/// The names that the user of this process can have: the last name of `home`,
/// and the account that a variable gives.
fn account_names(home: Option<&Path>) -> Vec<String> {
    let accounts = ["USERNAME", "USER", "LOGNAME"].map(std::env::var_os);
    let accounts = accounts.iter().flatten().map(|name| lossy(name.as_ref()));
    home.into_iter()
        .flat_map(forms)
        .filter_map(|home| last_name(&lossy(&home)))
        .chain(accounts)
        .collect()
}

/// The texts with a separator in `values`, which are arguments or the values of
/// variables: each value, and the part after its first `=`. [`Mask::new`]
/// leaves out the guest paths.
fn host_paths(values: impl Iterator<Item = String>) -> Vec<String> {
    values
        .flat_map(|value| {
            let part = value.split_once('=').map(|(_, part)| part.to_string());
            [Some(value), part]
        })
        .flatten()
        .filter(|path| path.contains(['/', '\\']))
        .collect()
}

/// Whether `path` is an absolute path in the guest's file system. Two
/// backslashes start a network share, whatever the name of its server is.
fn is_guest_path(path: &str) -> bool {
    let below = path.trim_start_matches(['/', '\\']);
    let is_absolute = below.len() < path.len() && !path.starts_with(r"\\");
    is_absolute && below.split(['/', '\\']).next().is_some_and(is_guest_root)
}

/// `store` as the caller spelled it, or `None` for a relative path. On Windows,
/// it is also `None` for a path with no drive and no server that has the text of
/// a guest path.
fn spelled_store(store: &Path) -> Option<String> {
    let path = store.to_string_lossy().into_owned();
    let is_guest = || is_guest_path(&path.to_lowercase());
    let is_known = store.is_absolute() || store.has_root() && !is_guest();
    is_known.then_some(path)
}

/// The last name of the directory `path`, or `None` for the root of a drive or
/// of a Unix host and for a path that ends in dots.
fn last_name(path: &str) -> Option<String> {
    let mut names = path.rsplit(std::path::is_separator);
    let last = names.find(|name| !name.is_empty())?;
    (!last.ends_with(':') && !matches!(last, "." | "..")).then(|| last.to_string())
}

/// Whether the characters before and at `at` are in one word.
fn is_inside_word(chars: &[char], at: usize) -> bool {
    let in_word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || *c == '_');
    at > 0 && in_word(chars.get(at - 1)) && in_word(chars.get(at))
}

/// Whether a path can go from a [`Root`] whose names end at `at` to a name
/// below it, or ends there.
fn ends_root(chars: &[char], at: usize, end: Option<usize>) -> bool {
    let goes_on = || match end {
        None => name_goes_on(chars, at, at),
        Some(_) => is_separator(chars.get(name_end(chars, at, end))),
    };
    match chars.get(at) {
        _ if end == Some(at) => true,
        None | Some('/' | '\\') => true,
        Some('.') if chars.get(at + 1).is_some_and(|c| c.is_alphanumeric()) => false,
        Some(c) => !(c.is_alphanumeric() || "_-~$@+%&#".contains(*c)) && !goes_on(),
    }
}

/// Each spelling of the console identities that `args` gives: the argument,
/// and the form that the boot prints.
fn identities(args: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for (index, arg) in args.iter().enumerate() {
        let value = match arg.strip_prefix(IDENTITY_FLAG) {
            Some("") => args.get(index + 1).map(String::as_str),
            Some(rest) => rest.strip_prefix('='),
            None => None,
        };
        let Some(value) = value else { continue };
        if let Ok(identity) = value.parse::<ConsoleIdentityOverride>() {
            found.extend([value.to_string(), identity.to_string()]);
        }
    }
    found
}

fn is_separator(c: Option<&char>) -> bool {
    matches!(c, Some('/' | '\\'))
}

/// The end of the run of separators at `at`. JSON and `{:?}` double a
/// backslash, so a run counts as one separator.
fn separators_end(chars: &[char], at: usize) -> usize {
    chars[at..]
        .iter()
        .position(|c| !is_separator(Some(c)))
        .map_or(chars.len(), |length| at + length)
}

/// The letter of the drive path `C:\` or `C:/` at `at`, in lower case.
fn drive_at(chars: &[char], at: usize) -> Option<char> {
    let inside_word = at > 0 && (chars[at - 1].is_alphanumeric() || chars[at - 1] == '_');
    match chars.get(at..at + 3) {
        Some([letter, ':', '/' | '\\']) if letter.is_ascii_alphabetic() && !inside_word => {
            Some(letter.to_ascii_lowercase())
        }
        _ => None,
    }
}

/// Whether a path can start at `at`.
fn starts_word(chars: &[char], at: usize) -> bool {
    at.checked_sub(1)
        .map(|before| chars[before])
        .is_none_or(|c| c.is_whitespace() || OPENS_WORD.contains(c))
}

/// The absolute path that starts at `at`, if one does.
fn opening(chars: &[char], at: usize) -> Option<Opening> {
    let drive = |at: usize| {
        drive_at(chars, at).map(|letter| Opening {
            kind: Kind::Drive(letter),
            names_at: at + 2,
        })
    };
    if let Some(opening) = drive(at) {
        return Some(opening);
    }
    if !is_separator(chars.get(at)) || !starts_word(chars, at) {
        return None;
    }
    let before = at.checked_sub(1).map(|before| chars[before]);
    let share = |names_at| {
        Some(Opening {
            kind: Kind::Share,
            names_at,
        })
    };
    let first = separators_end(chars, at);
    let doubled = first - at > 1;
    // The prefixes `\\?\` and `\\.\`.
    if doubled && matches!(chars.get(first), Some('?' | '.')) && is_separator(chars.get(first + 1))
    {
        let device = separators_end(chars, first + 1);
        if let Some(opening) = drive(device) {
            return Some(opening);
        }
        let is_unc = chars
            .get(device..device + 3)
            .is_some_and(|name| name.iter().collect::<String>().eq_ignore_ascii_case("UNC"));
        if is_unc && is_separator(chars.get(device + 3)) {
            return share(device + 3);
        }
        return share(first + 1);
    }
    let starts_name = chars
        .get(first)
        .is_some_and(|c| c.is_alphanumeric() || "_.~$@%".contains(*c));
    if !starts_name || drive_at(chars, first).is_some() {
        return None;
    }
    if first - at == 2 && chars[at] == '/' && before == Some(':') {
        // The address of a web page.
        return None;
    }
    if first - at == 2 || doubled && chars[at] == '\\' {
        return share(at);
    }
    Some(Opening {
        kind: Kind::Rooted,
        names_at: at,
    })
}

/// The start of a path at `at` where [`opening`] sees none: a relative path, or
/// an absolute one whose first name starts with a mark, such as `/[old]/a`.
/// Only a known path shows that such a text is a path.
fn unmarked_opening(chars: &[char], at: usize) -> Opening {
    let kind = if is_separator(chars.get(at)) {
        Kind::Rooted
    } else {
        Kind::Relative
    };
    Opening { kind, names_at: at }
}

/// Whether the backslash before `name` can start an escape of `{:?}` text.
fn starts_with_escape(name: &str) -> bool {
    let hex = |byte: Option<&u8>| byte.is_some_and(u8::is_ascii_hexdigit);
    match name.as_bytes() {
        [b'n' | b'r' | b't' | b'0', ..] | [b'u', b'{', ..] => true,
        [b'x', digits @ ..] => hex(digits.first()) && hex(digits.get(1)),
        _ => false,
    }
}

/// Whether `name` is the first name of a path in the guest's file system.
fn is_guest_root(name: &str) -> bool {
    name.starts_with("dev_") || matches!(name, "app_home" | "host_root")
}

/// Where the path at `start` ends, if the text says so: at the first quote
/// from `at` on that closes it, or at the end of an argument.
fn known_end(chars: &[char], start: usize, at: usize, argument: bool) -> Option<usize> {
    let before = start.checked_sub(1).map(|before| chars[before]);
    if let Some(quote @ ('"' | '\'' | '`')) = before {
        let closes = |i: &usize| {
            chars[*i] == quote && !chars.get(i + 1).is_some_and(|c| c.is_alphanumeric())
        };
        return (at..chars.len()).find(closes);
    }
    (argument && matches!(before, None | Some('='))).then_some(chars.len())
}

/// The names from the separators at `at` on.
fn names(chars: &[char], mut at: usize, end: Option<usize>) -> Names {
    let mut names = Vec::new();
    let mut open = false;
    while is_separator(chars.get(at)) && end != Some(at) {
        let start = separators_end(chars, at);
        at = name_end(chars, start, end);
        open = at == start;
        if open {
            break;
        }
        names.push(chars[start..at].iter().collect());
    }
    Names {
        names,
        open,
        end: at,
    }
}

fn name_end(chars: &[char], start: usize, end: Option<usize>) -> usize {
    let mut at = start;
    // A name that goes on at one word goes on to its separator. A new scan at
    // each space of a long run would be cubic in the length of the run.
    let mut goes_on = false;
    while at < chars.len() {
        let ends = end == Some(at)
            || is_separator(chars.get(at))
            || another_path_follows(chars, at)
            || end.is_none() && ends_path(chars, start, at);
        if ends {
            break;
        }
        if end.is_none() && !goes_on && may_end_path(chars, at) {
            goes_on = name_goes_on(chars, start, at);
            if !goes_on {
                break;
            }
        }
        at += 1;
    }
    at
}

/// Whether the character at `at` ends a path whose last name starts at
/// `start`.
fn ends_path(chars: &[char], start: usize, at: usize) -> bool {
    let ends_word = chars.get(at + 1).is_none_or(|c| c.is_whitespace());
    let closes = |open: char| ends_word && !chars[start..at].contains(&open);
    match chars[at] {
        '"' | '<' | '>' | '|' | '*' | '?' | '`' => true,
        ':' => ends_word,
        ')' => closes('('),
        ']' => closes('['),
        '}' => closes('{'),
        c => c.is_control(),
    }
}

/// Whether the character at `at` ends a word and can be in a name or after
/// a path.
fn may_end_path(chars: &[char], at: usize) -> bool {
    let ends_word = || chars.get(at + 1).is_none_or(|c| c.is_whitespace());
    chars[at].is_whitespace() || ",;'".contains(chars[at]) && ends_word()
}

/// Whether a drive path starts at `at`, or a path starts after the space or
/// the list mark at `at`.
fn another_path_follows(chars: &[char], at: usize) -> bool {
    let between = |c: &char| c.is_whitespace() || OPENS_WORD.contains(*c);
    if drive_at(chars, at).is_some() {
        return true;
    }
    if !between(&chars[at]) {
        return false;
    }
    let after = &chars[at + 1..];
    let next = &after[after.iter().take_while(|c| between(c)).count()..];
    let climbs = matches!(next, ['.', '.', '/' | '\\', ..]);
    climbs || (chars[at].is_whitespace() || ":;".contains(chars[at])) && is_separator(next.first())
}

#[cfg(test)]
thread_local! {
    /// How many times [`name_goes_on`] ran on this thread.
    static SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether the name that starts at `start` goes on at `from`: a later word of
/// the same phrase holds a separator.
fn name_goes_on(chars: &[char], start: usize, from: usize) -> bool {
    #[cfg(test)]
    SCANS.set(SCANS.get() + 1);
    let mut word = from;
    for at in from..chars.len() {
        if is_separator(chars.get(at)) {
            return true;
        }
        if ends_path(chars, start, at) || another_path_follows(chars, at) {
            return false;
        }
        if chars[at].is_whitespace() {
            word = at + 1;
        }
        // A `key=value` field starts here.
        if chars[at] == '=' && at > word {
            return false;
        }
    }
    false
}

/// Whether `word` has the 8.3 form that Windows makes for `name`, such as
/// `JOHNSM~1` for `John Smith`.
fn is_short_form(word: &str, name: &str) -> bool {
    let upper = |text: &str| -> String {
        text.chars()
            .filter(|c| !matches!(c, ' ' | '.'))
            .map(|c| if "+,;=[]".contains(c) { '_' } else { c })
            .flat_map(char::to_uppercase)
            .collect()
    };
    let split = |text: &str| -> (String, String) {
        match text.rsplit_once('.') {
            Some((base, extension)) if !base.is_empty() => {
                (upper(base), upper(extension).chars().take(3).collect())
            }
            _ => (upper(text), String::new()),
        }
    };
    let (word, word_extension) = split(word);
    let (name, name_extension) = split(name);
    let Some((stem, number)) = word.rsplit_once('~') else {
        return false;
    };
    let is_number = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
    if !is_number || stem.is_empty() || word_extension != name_extension {
        return false;
    }
    if name.starts_with(stem) {
        return true;
    }
    // After four equal stems, Windows takes two characters and a hash.
    let head: String = name.chars().take(2).collect();
    stem.strip_prefix(&head)
        .is_some_and(|hash| hash.len() == 4 && hash.chars().all(|c| c.is_ascii_hexdigit()))
}

#[cfg(test)]
#[path = "tests/mask_scan_tests.rs"]
mod scan_tests;

#[cfg(test)]
#[path = "tests/mask_tests.rs"]
mod tests;
