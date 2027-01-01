//! Writes the host paths of a log relative to the run folder or to the home
//! folder.

use std::path::Path;

/// What stands for the home folder.
const HOME: &str = "~";

/// A folder that a path of the log can be below.
#[derive(Debug, PartialEq, Eq)]
struct Folder {
    /// Its names, with an empty first one for a path that starts with a
    /// separator.
    names: Vec<String>,
    /// How many folders it is above the run folder, or `None` for the home
    /// folder.
    up: Option<usize>,
    /// Whether the names start at the working directory.
    is_relative: bool,
}

/// Where the process runs.
#[derive(Debug)]
struct Host<'a> {
    /// The working directory.
    cwd: &'a str,
    /// Whether the host is Windows: a name matches in any case and can have an
    /// 8.3 short form.
    is_windows: bool,
    /// The real path of a path, or `None` if the path does not exist.
    real_path: fn(&str) -> Option<String>,
}

/// The folders that the paths of a log are relative to.
#[derive(Debug)]
pub(crate) struct Folders {
    /// The deepest folder first, and the home folder before an equal one.
    folders: Vec<Folder>,
    /// [`Host::is_windows`].
    is_windows: bool,
    /// [`Host::real_path`].
    real_path: fn(&str) -> Option<String>,
}

impl Folders {
    /// The folders for the log in the folder `run`.
    pub(crate) fn of_run(run: &Path) -> Self {
        let homes = std::env::home_dir().map_or_else(Vec::new, |home| spellings(&home));
        let cwd = std::env::current_dir().unwrap_or_default();
        let host = Host {
            cwd: &cwd.to_string_lossy(),
            is_windows: cfg!(windows),
            real_path,
        };
        Self::new(&spellings(run), &homes, &host)
    }

    /// Each of `runs` is a spelling of the run folder, and each of `homes` one of
    /// the home folder.
    fn new(runs: &[String], homes: &[String], host: &Host<'_>) -> Self {
        let homes: Vec<Vec<String>> = homes.iter().map(|home| names_of(home)).collect();
        // The root of a drive or of a host is no folder of the user.
        let homes = homes.into_iter().filter(|home| home.len() > 1);
        let mut folders: Vec<Folder> = homes
            .map(|names| Folder {
                names,
                up: None,
                is_relative: false,
            })
            .collect();
        let home_count = folders.len();
        for run in runs {
            let names = names_of(run);
            for length in 2..=names.len() {
                let above = &names[..length];
                // A path from a folder above the home folder would name the home
                // folder.
                let has_home = folders[..home_count]
                    .iter()
                    .any(|home| home.names.starts_with(above));
                if !has_home {
                    folders.push(Folder {
                        names: above.to_vec(),
                        up: Some(names.len() - length),
                        is_relative: false,
                    });
                }
            }
        }
        let mut found = Self {
            folders,
            is_windows: host.is_windows,
            real_path: host.real_path,
        };
        let relative = found.relative_folders(&found.folders[..home_count], &names_of(host.cwd));
        found.folders.extend(relative);
        found
            .folders
            .sort_by_key(|folder| std::cmp::Reverse(folder.names.len()));
        found
    }

    /// Each path from `cwd` that names one of `homes`, for that folder and for
    /// the folders below it.
    fn relative_folders(&self, homes: &[Folder], cwd: &[String]) -> Vec<Folder> {
        let mut relative = Vec::new();
        for home in homes {
            let pairs = home.names.iter().zip(cwd);
            let common = pairs.take_while(|(name, text)| self.after_name(name, text) == Some(""));
            // The path goes up to a folder above the home folder, and then down.
            let most = common.count().min(home.names.len() - 1);
            let below = |folder: &&Folder| folder.names.starts_with(&home.names);
            for folder in self.folders.iter().filter(below) {
                for kept in 1..=most {
                    let mut names = vec!["..".to_owned(); cwd.len() - kept];
                    names.extend_from_slice(&folder.names[kept..]);
                    relative.push(Folder {
                        names,
                        up: folder.up,
                        is_relative: true,
                    });
                }
            }
        }
        relative
    }

    /// `text` with each path below one of the folders written from there. Any
    /// other path stays whole.
    pub(crate) fn relative(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut before = None;
        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            let found = self.folders.iter().find_map(|folder| {
                let (after, separator) = self.after(folder, before, rest)?;
                Some((folder, after, separator))
            });
            if let Some((folder, after, separator)) = found {
                without_device_prefix(&mut out);
                out.push_str(&match folder.up {
                    None => HOME.to_owned(),
                    Some(0) => ".".to_owned(),
                    Some(up) => vec![".."; up].join(separator),
                });
                before = rest[..rest.len() - after.len()].chars().next_back();
                rest = after;
            } else {
                out.push(c);
                before = Some(c);
                rest = &rest[c.len_utf8()..];
            }
        }
        out
    }

    /// The text after `folder`, if `text` starts with its path, and the last
    /// separator in that path. `before` is the character before `text`.
    fn after<'a>(
        &self,
        folder: &Folder,
        before: Option<char>,
        text: &'a str,
    ) -> Option<(&'a str, &'a str)> {
        let mut rest = text;
        let mut separator = "/";
        let mut has_short_name = false;
        if folder.is_relative {
            if before.is_some_and(|c| is_separator(c) || c == '.') {
                return None;
            }
            let here = |text: &'a str| text.strip_prefix('.')?.strip_prefix(is_separator);
            while let Some(after) = here(rest) {
                rest = after.trim_start_matches(is_separator);
            }
        }
        for (index, name) in folder.names.iter().enumerate() {
            if index == 0 {
                let goes_on = |c: char| goes_on_name(c) || name.is_empty() && is_separator(c);
                if before.is_some_and(goes_on) {
                    return None;
                }
            } else {
                let after = rest.trim_start_matches(is_separator);
                separator = &rest[..rest.len() - after.len()];
                if separator.is_empty() {
                    return None;
                }
                rest = after;
            }
            rest = match self.after_name(name, rest) {
                Some(after) => after,
                None => {
                    has_short_name = true;
                    self.after_short_name(rest)?
                }
            };
        }
        let path = &text[..text.len() - rest.len()];
        // One name with no separator can be a word and no path.
        let is_word = !path.contains(is_separator) && !rest.starts_with(is_separator);
        if folder.is_relative && is_word || has_short_name && !self.is_real(folder, path) {
            return None;
        }
        // The name of the folder can also go on after a space. The home folder
        // must not show, so `has_longer_name` does not apply to it.
        let is_longer = goes_on(rest) || folder.up.is_some() && has_longer_name(rest);
        (!is_longer).then_some((rest, separator))
    }

    fn after_name<'a>(&self, name: &str, text: &'a str) -> Option<&'a str> {
        let mut rest = text.chars();
        for expected in name.chars() {
            let found = rest.next()?;
            let same = found == expected
                || self.is_windows && found.to_lowercase().eq(expected.to_lowercase());
            if !same {
                return None;
            }
        }
        Some(rest.as_str())
    }

    /// The text after the name at the start of `text`, if that name can be an
    /// 8.3 short form, such as `JOHNSM~1`.
    fn after_short_name<'a>(&self, text: &'a str) -> Option<&'a str> {
        if !self.is_windows {
            return None;
        }
        let at = text.find(|c: char| c == '~' || is_separator(c) || c.is_whitespace())?;
        let mut rest = text[at..].strip_prefix('~')?.chars();
        while goes_on(rest.as_str()) {
            rest.next();
        }
        Some(rest.as_str())
    }

    /// Whether the host finds `folder` at `path`. A short form can belong to
    /// another folder with a similar name.
    fn is_real(&self, folder: &Folder, path: &str) -> bool {
        (self.real_path)(path).is_some_and(|real| {
            let real = names_of(&real);
            let same = |other: &&Folder| other.up == folder.up && !other.is_relative;
            self.folders.iter().filter(same).any(|f| f.names == real)
        })
    }
}

/// The path of `path` with no links and no short forms.
fn real_path(path: &str) -> Option<String> {
    let real = std::fs::canonicalize(path).ok()?;
    Some(real.to_string_lossy().into_owned())
}

/// The absolute path of `folder`, and the one with no links.
fn spellings(folder: &Path) -> Vec<String> {
    let mut found: Vec<String> = [std::path::absolute(folder), std::fs::canonicalize(folder)]
        .into_iter()
        .flatten()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    found.dedup();
    found
}

/// The names of the absolute path `path`, without the prefix `\\?\` of Windows.
fn names_of(path: &str) -> Vec<String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let below = path.trim_start_matches(is_separator);
    let root = (below.len() < path.len()).then(String::new);
    let names = below.split(is_separator).filter(|name| !name.is_empty());
    root.into_iter().chain(names.map(str::to_owned)).collect()
}

/// Removes the prefix `\\?\` of a Windows path from the end of `out`. Quoted
/// text has each backslash twice.
fn without_device_prefix(out: &mut String) {
    for prefix in [r"\\\\?\\", r"\\?\"] {
        if out.ends_with(prefix) {
            out.truncate(out.len() - prefix.len());
            return;
        }
    }
}

fn is_separator(c: char) -> bool {
    matches!(c, '/' | '\\')
}

fn goes_on_name(c: char) -> bool {
    c.is_alphanumeric() || "_-~$@+%&#".contains(c)
}

/// Whether `rest` can be the end of a longer name and a path below it, such as
/// ` Games\x` in `D:\PS3 Games\x`. A new path can start after a space.
fn has_longer_name(rest: &str) -> bool {
    let end = rest.find(|c: char| is_separator(c) || "\"<>|:*?\n".contains(c));
    let Some((name, after)) = end.and_then(|at| rest.split_at_checked(at)) else {
        return false;
    };
    !name.is_empty() && !name.ends_with(' ') && after.starts_with(is_separator)
}

/// Whether `rest` continues the name before it.
fn goes_on(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        // A full stop can also end a sentence.
        Some('.') => chars.next().is_some_and(goes_on_name),
        Some(c) => goes_on_name(c),
        None => false,
    }
}

#[cfg(test)]
#[path = "tests/folders_tests.rs"]
mod tests;
