# Giving away a build

An ordinary release build holds the home directory of the person who
built it: the compiler puts the source path of each dependency into the
program for the panic messages. Build a program for someone else with
the script instead:

```bash
bash .github/dist.sh build                      # without decryption
bash .github/dist.sh build --features decrypt
```

The script builds with the `dist` profile of
[.config/dist.toml](../../.config/dist.toml), then searches the program
for the builder's directories. It fails if it finds one. The program is
`target/dist/cellgov.exe` on Windows or `target/dist/cellgov` on Linux.

- **Give away that one file only.** The files beside it, such as
  `cellgov.exe.trim-paths.json`, `cellgov.pdb` and `cellgov.d`, hold the
  builder's directories.
- **Keep `cellgov.pdb` from a Windows build.** With this file beside the
  program, a backtrace names functions, files and lines. Without it, a
  backtrace on Windows is empty. The panic message always names the file
  and the line. On Linux the program itself holds what a backtrace needs, and is about
  twice the size of an ordinary release build.
- **The program looks for the checkout in the current directory.** An
  ordinary build remembers the checkout that it was built from. Run a
  program from `target/dist` in the root of a checkout if the command
  reads `tests/fixtures` or `title_manifests`. In another directory the
  program names the directory that it does not find, on stderr.
- **The profile has a build directory of its own.** Its first build
  compiles every crate, and no other build compiles again because of it.

To check a program that you already have, name it:

```bash
bash .github/dist.sh check <program>
```

A panic in a dependency then prints a path such as
`/cargo/registry/<id>/serde_json-1.0.157/src/value/index.rs`, which names
the crate, its version and the file.
