//! Masks host paths and console identifiers in the text that enters a log.
//!
//! A path below a known directory keeps the part below it. Any other
//! absolute host path, and a relative path that leaves the working directory,
//! keep only the last name. The text of a line does not say where a path
//! with a space ends, so a mask can also take words that follow a path.

use std::path::Path;

use cellgov_compare::ConsoleIdentityOverride;
use runner_ps3::transcript::redact_identifiers;

/// What stands for the program's own path.
const PROGRAM: &str = "cellgov";
/// What stands for the directories of a path below no known directory.
const OTHER: &str = "<path>";
/// What stands for a console identity from the command line.
const IDENTITY: &str = "<console-identity>";
const IDENTITY_FLAG: &str = "--console-identity";
/// The marks that can stand directly before a path.
const OPENS_WORD: &str = "\"'`=([{<,;:|";

/// How an absolute path starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `C:\`, with the letter in lower case.
    Drive(char),
    /// `\\server\share`, or a device path.
    Share,
    /// One separator: a Unix path, or a path on the current drive.
    Rooted,
}

/// The start of an absolute path in a text.
#[derive(Debug, Clone, Copy)]
struct Opening {
    kind: Kind,
    /// Where the separators before the first name are.
    names_at: usize,
}

/// A directory with a label, or the program's file.
#[derive(Debug)]
struct Root {
    label: &'static str,
    kind: Kind,
    names: Vec<Vec<char>>,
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

/// What the log of one process hides.
#[derive(Debug)]
pub(super) struct Mask {
    roots: Vec<Root>,
    identities: Vec<String>,
    /// Whether names ignore case and can have an 8.3 short form.
    windows: bool,
}

impl Mask {
    /// The mask for this process. `store` encloses the PS3 VFS root.
    pub(super) fn of_process(store: &Path) -> Self {
        let directories = [
            ("<vfs>", Some(store.to_path_buf())),
            ("<cwd>", std::env::current_dir().ok()),
            ("<tmp>", Some(std::env::temp_dir())),
            ("<home>", std::env::home_dir()),
            (PROGRAM, std::env::current_exe().ok()),
        ];
        let mut roots = Vec::new();
        for (label, directory) in directories {
            let Some(directory) = directory else { continue };
            // The second form has no link and no 8.3 short name.
            let forms = [
                std::path::absolute(&directory),
                std::fs::canonicalize(&directory),
            ];
            for form in forms.into_iter().flatten() {
                roots.push((label, form.to_string_lossy().into_owned()));
            }
        }
        let args: Vec<String> = std::env::args_os()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        Self::new(&roots, &args, cfg!(windows))
    }

    /// A mask for the directories `roots`, each with its label, and the
    /// console identities in `args`. The first of two equal directories wins.
    fn new(roots: &[(&'static str, String)], args: &[String], windows: bool) -> Self {
        Self {
            roots: roots
                .iter()
                .filter_map(|(label, path)| Root::parse(label, path))
                .collect(),
            identities: identities(args),
            windows,
        }
    }

    /// `text` as the log holds it.
    pub(super) fn line(&self, text: &str) -> String {
        self.mask(text, false)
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
        let mut masked = self.paths(text, argument);
        for identity in &self.identities {
            masked = masked.replace(identity, IDENTITY);
        }
        redact_identifiers(&masked)
    }

    fn paths(&self, text: &str, argument: bool) -> String {
        if !text.contains(['/', '\\']) {
            return text.to_string();
        }
        let climbs = text.contains("..");
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        while at < chars.len() {
            let end = known_end(&chars, at, argument);
            let path = match opening(&chars, at) {
                Some(opening) => self.path(&chars, opening, end),
                None if climbs => self.relative_path(&chars, at, end),
                None => None,
            };
            match path {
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

    /// The masked form and the end of the path at `opening`, or `None` for a
    /// text that is no host path.
    fn path(
        &self,
        chars: &[char],
        opening: Opening,
        end: Option<usize>,
    ) -> Option<(String, usize)> {
        let mut known: Option<(&Root, usize)> = None;
        for root in &self.roots {
            if let Some(at) = self.root_end(chars, opening, root, end) {
                if known.is_none_or(|(_, longest)| at > longest) {
                    known = Some((root, at));
                }
            }
        }
        if let Some((root, at)) = known {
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
    /// leaves the working directory. In an argument, a path that does not leave
    /// it comes back unchanged.
    fn relative_path(
        &self,
        chars: &[char],
        at: usize,
        end: Option<usize>,
    ) -> Option<(String, usize)> {
        if !starts_word(chars, at) {
            return None;
        }
        // A name on a Unix host can hold a backslash.
        let separates = |c: char| c == '/' || self.windows && c == '\\';
        // A path after a mark in the first name has its own start.
        let ends_first = |c: &char| {
            separates(*c) || OPENS_WORD.contains(*c) || end.is_none() && c.is_whitespace()
        };
        let first_end = at + chars[at..].iter().position(ends_first)?;
        if first_end == at || !separates(chars[first_end]) {
            return None;
        }
        let mut all = names(chars, first_end, end);
        all.names
            .insert(0, chars[at..first_end].iter().collect::<String>());
        let mut depth = 0_i64;
        let leaves = all.names.iter().any(|name| {
            depth += match name.as_str() {
                "." => 0,
                ".." => -1,
                _ => 1,
            };
            depth < 0
        });
        if leaves {
            return Some(all.last_only());
        }
        // An argument is one path, so no word in it starts another one.
        let is_argument = end == Some(chars.len());
        is_argument.then(|| (chars[at..all.end].iter().collect(), all.end))
    }

    /// Where `root` ends in the path at `opening`, if the path is `root` or
    /// is below it.
    fn root_end(
        &self,
        chars: &[char],
        opening: Opening,
        root: &Root,
        end: Option<usize>,
    ) -> Option<usize> {
        let on_current_drive = opening.kind == Kind::Rooted && matches!(root.kind, Kind::Drive(_));
        if opening.kind != root.kind && !on_current_drive {
            return None;
        }
        let mut at = opening.names_at;
        for name in &root.names {
            if !is_separator(chars.get(at)) {
                return None;
            }
            at = separators_end(chars, at);
            at = self.name_match(chars, at, name)?;
        }
        let goes_on = || match end {
            None => name_goes_on(chars, at, at),
            Some(_) => is_separator(chars.get(name_end(chars, at, end))),
        };
        let ends = match chars.get(at) {
            _ if end == Some(at) => true,
            None | Some('/' | '\\') => true,
            Some('.') if chars.get(at + 1).is_some_and(|c| c.is_alphanumeric()) => false,
            Some(c) => !(c.is_alphanumeric() || "_-~$@+%&#".contains(*c)) && !goes_on(),
        };
        ends.then_some(at)
    }

    /// Where `name` or its 8.3 short form ends, if it is at `at`.
    fn name_match(&self, chars: &[char], at: usize, name: &[char]) -> Option<usize> {
        let end = at + name.len();
        let same = chars.get(at..end).is_some_and(|text| {
            text.iter()
                .zip(name)
                .all(|(a, b)| a == b || self.windows && a.to_lowercase().eq(b.to_lowercase()))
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
    /// `None` for a relative path, and for the root of a drive, of a share or
    /// of a Unix host: the names below such a root are not CellGov's.
    fn parse(label: &'static str, path: &str) -> Option<Self> {
        let chars: Vec<char> = path.chars().collect();
        let opening = opening(&chars, 0)?;
        let names = names(&chars, opening.names_at, Some(chars.len())).names;
        let root_names = match opening.kind {
            // The server and the share.
            Kind::Share => 2,
            Kind::Drive(_) | Kind::Rooted => 0,
        };
        (names.len() > root_names).then(|| Self {
            label,
            kind: opening.kind,
            names: names.iter().map(|name| name.chars().collect()).collect(),
        })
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

/// Where the path at `at` ends, if the text says so: at the quote that closes
/// it, or at the end of an argument.
fn known_end(chars: &[char], at: usize, argument: bool) -> Option<usize> {
    let before = at.checked_sub(1).map(|before| chars[before]);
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
    while at < chars.len() {
        let ends = end == Some(at)
            || is_separator(chars.get(at))
            || another_path_follows(chars, at)
            || end.is_none()
                && (ends_path(chars, start, at)
                    || may_end_path(chars, at) && !name_goes_on(chars, start, at));
        if ends {
            break;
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

/// Whether the name that starts at `start` goes on at `from`: a later word of
/// the same phrase holds a separator.
fn name_goes_on(chars: &[char], start: usize, from: usize) -> bool {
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
#[path = "tests/mask_tests.rs"]
mod tests;
