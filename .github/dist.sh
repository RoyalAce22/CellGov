#!/usr/bin/env bash
# Builds the CLI to give to someone else, and checks that a program does
# not hold a directory of the person who built it.
#
#   dist.sh build [cargo args...]   builds with .config/dist.toml, then checks
#   dist.sh check <program>         checks one program
#
# docs/guides/giving_away_a_build.md is the guide.

set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)

# Reads bytes and writes them in one form: lowercase, `/` for each run of
# separators, and no NUL, which also makes ASCII of UTF-16. A path then
# has one spelling. `grep -i` is no substitute: the grep 3.0 of Git for
# Windows finds no `-F` pattern that holds a backslash when `-i` is set.
one_spelling() {
    LC_ALL=C tr -d '\0' | LC_ALL=C tr 'A-Z\\' 'a-z/' | LC_ALL=C tr -s /
}

# Prints the directory that <dir> is when each link in it is followed, or
# <dir> if there is no such directory.
real_dir() {
    (cd "$1" 2>/dev/null && pwd -P) || printf '%s\n' "$1"
}

# Prints the directories to look for, one on each line: the home, cargo
# and rustup directories, and the source directories of this checkout.
# Each one comes also with its links followed, because the compiler writes
# that name into the debug information. On Windows each one comes in the
# drive form and in the Git Bash form.
builder_dirs() {
    local dir form
    for dir in "${HOME:-}" "${USERPROFILE:-}" "${CARGO_HOME:-${HOME:-}/.cargo}" \
        "${RUSTUP_HOME:-${HOME:-}/.rustup}" \
        "$root/apps" "$root/bridges" "$root/crates"; do
        [ -n "$dir" ] || continue
        for form in "$dir" "$(real_dir "$dir")"; do
            if command -v cygpath >/dev/null; then
                cygpath -m "$form"
                cygpath -u "$form"
            else
                printf '%s\n' "$form"
            fi
        done
    done | one_spelling | sed 's:/*$:/:' | LC_ALL=C sort -u
}

# Prints the number of paths in the file <program> that are below a
# builder directory.
builder_paths() {
    local dirs
    dirs=$(builder_dirs)
    # Every absolute path is below `/`.
    if printf '%s\n' "$dirs" | grep -qx /; then
        echo "dist.sh: a builder directory is the root directory, so nothing can be checked" >&2
        return 2
    fi
    one_spelling <"$1" | count -F "$dirs"
}

# Prints how often a grep pattern matches in standard input. Status 1 of
# grep says that nothing matched.
count() {
    { LC_ALL=C grep -a -o "$@" || [ $? -eq 1 ]; } | wc -l | tr -d ' '
}

# Fails unless the search finds a builder path in each spelling that a
# program can hold, and finds nothing in a file with none.
probe() {
    local dir home seeded clean
    dir=$(mktemp -d)
    home=$HOME
    if command -v cygpath >/dev/null; then home=$(cygpath -m "$HOME"); fi
    {
        printf 'a%s/x.rs\0' "$home"
        printf 'b%s\\x.rs\0' "${home//\//\\}"
        printf 'c%s\\\\x.rs\0' "${home//\//\\\\}"
        printf '%s/x.rs' "$home" | sed 's/./&\n/g' | tr '\n' '\0'
    } >"$dir/seeded"
    printf '/cargo/registry/0/x-1.0.0/src/lib.rs\0' >"$dir/clean"
    seeded=$(builder_paths "$dir/seeded")
    clean=$(builder_paths "$dir/clean")
    rm -rf "$dir"
    if [ "$seeded" -ne 4 ] || [ "$clean" -ne 0 ]; then
        echo "dist.sh: the search found $seeded of 4 seeded paths, and $clean in a file with none" >&2
        return 1
    fi
}

# Fails when <program> holds a builder path. Fails also when it holds no
# trimmed path of clap_builder, which each CLI links: cargo then gives the
# trimmed paths another form, or the search does not read the program. The
# standard library brings trimmed paths of its own into every program, so
# they show nothing.
check() {
    local program=$1 found trimmed
    if ! [ -f "$program" ]; then
        echo "dist.sh: no file $program" >&2
        return 2
    fi
    probe
    found=$(builder_paths "$program")
    trimmed=$(one_spelling <"$program" | count -E '/cargo/registry/[0-9a-f]+/clap_builder-')
    echo "dist.sh: $program holds $found paths of its builder, and $trimmed trimmed paths of clap_builder"
    if [ "$found" -ne 0 ] || [ "$trimmed" -eq 0 ]; then
        echo "dist.sh: do not give $program away; build it with '$0 build'" >&2
        return 1
    fi
}

build() {
    local program
    cd "$root"
    # Cargo trims the name that it has for its directory, and the compiler
    # writes the name with each link followed. So cargo gets that name.
    CARGO_HOME=$(real_dir "${CARGO_HOME:-$HOME/.cargo}")
    if command -v cygpath >/dev/null; then CARGO_HOME=$(cygpath -w "$CARGO_HOME"); fi
    export CARGO_HOME
    # Cargo names the program that it built. With `--target` or another
    # target directory, `target/dist` can hold an older program.
    program=$(cargo build --config .config/dist.toml --profile dist --locked -p cellgov_cli \
        --message-format json-render-diagnostics "$@" |
        sed -n 's/.*"executable":"\([^"]*\)".*/\1/p' | sed 's:\\\\:/:g')
    check "$program"
    echo "dist.sh: give away $program only"
}

case "${1:-}" in
    build)
        shift
        build "$@"
        ;;
    check) check "${2:?program}" ;;
    *)
        echo "usage: $0 {build [cargo args...]|check <program>}" >&2
        exit 2
        ;;
esac
