# cellgov command reference

`cellgov` is the one binary: it installs a PS3 game, boots it through
the deterministic runtime, and diffs the result. This page is the full
reference. `cellgov --help` and `cellgov <command> --help` print the
same descriptions, examples, and flags in terminal form.

Every command accepts `-h`/`--help`, and `cellgov --version` reports the
build. Flags take either `--flag value` or `--flag=value`. A scalar flag
repeated at one level is refused rather than taking the last value; a
global repeated on both sides of the command name is the one exception,
where the spelling nearer the command wins.

## Exit codes

```
Exit codes:
  0    success
  1    the operation ran and failed
  2    usage error
  3    runs that had to reproduce each other disagreed
  4    a subprocess failed, or a verification diverged
  5    a boot moved off its committed anchor
  >=10 an outcome particular to one command; its own help names it
```

A command with an outcome the contract above does not cover gives it a
status of 10 or more and names it in its own section below.

## Global options

Accepted anywhere on the line, before or after the command. A global
that the named command would ignore is a usage error rather than a
silent no-op, so a flag that reached the wrong command is visible.

| Option | Value | Description |
| --- | --- | --- |
| `--vfs-root` | `DIR` | PS3 VFS root (default: CELLGOV_PS3_VFS_ROOT, then vfs/dev_hdd0). |
| `--format` | `FORMAT` | Report rendering. One of `human`, `json`. Default `human`. |
| `--quiet` | -- | Suppress progress and other non-essential stderr. |
| `-v, --verbose` | -- | Print more detail about what the command did. |
| `--no-color` | -- | Never emit SGR colour sequences. |
| `--no-progress` | -- | Never render a progress bar. |
| `--force-ansi` | -- | Assume a Windows console with no VT marker processes ANSI sequences. |
| `--no-input` | -- | Never prompt; a needed confirmation becomes a usage error. |
| `-y, --yes` | -- | Answer every confirmation prompt yes. |

## Streams

Results go to stdout: tables, JSON, requested data, and nothing else.
Everything about producing the result goes to stderr: the progress bar,
the selection banner, warnings, and errors. A `--format json` consumer
can therefore read stdout blind.

## Terminal behavior

Three properties of the progress display hold for every command that
renders one.

- **Escape sequences on Windows.** A console processes them only when
  its terminal turned VT on, and nothing reports which one did, so the
  bar animates when `WT_SESSION`, `ConEmuANSI=ON`, `ANSICON`,
  `TERM_PROGRAM` or `TERM` names a terminal that does, and falls back to
  plain threshold lines otherwise. `--force-ansi`, or `CELLGOV_FORCE_ANSI`
  set once for the console, answers for a host that exports none of them.
- **Interruption.** A Ctrl-C while a bar is up stops the render
  thread, restores the cursor and clears the taskbar state, then ends
  the process as the default action would: killed by SIGINT on Unix,
  so a shell loop driving the command breaks; exited
  `STATUS_CONTROL_C_EXIT` on Windows. A command whose child boot died
  that way dies the same way. A `kill -9` or a crash skips the restore;
  `tput cnorm`, or any command that resets the terminal, brings the
  cursor back. The interruption itself costs nothing: an install writes
  into a `.staging-*` sibling and commits by rename, so an interrupted
  run leaves the previous tree intact and the next run sweeps the
  residue.
- **The render thread is presentation-only.** Worker threads never
  block on it, so a wedged or redirected stderr cannot stall an install
  or a bench run.

A command that streams lines while it works caps the bar at plain
threshold lines, which interleave harmlessly; the animated bar is
reserved for commands that are quiet until they report.

## Environment

| Variable | Scope | Effect |
| --- | --- | --- |
| `CELLGOV_KEYS` | operator | Override the key-vault file. |
| `CELLGOV_PS3_VFS_ROOT` | operator | Override the PS3 VFS root. |
| `CELLGOV_<TITLE_ID>_CONTENT_DIR` | operator | Override one title's installed content directory. |
| `CELLGOV_NO_COLOR` | operator | Disable color for this program. |
| `CELLGOV_FORCE_ANSI` | operator | Force ANSI terminal output. |
| `CELLGOV_PS3_HOST` | operator | Name the console the PS3 runner talks to. |
| `CELLGOV_PS3_PROFILE` | operator | Name the console profile a PS3 runner run claims. |
| `CELLGOV_FW_DEBUG` | debug | Trace firmware package decryption. |
| `CELLGOV_BOOT_TRACE_MEM` | debug | Record boot memory tracing. |
| `CELLGOV_RUNGAME_PROFILE` | debug | Print host-time boot spans. |
| `CELLGOV_HLE_RETURN_WATCH` | debug | Watch HLE return NIDs. |
| `CELLGOV_HLE_RETURN_WATCH_PCS` | debug | Limit an HLE watch to PCs. |
| `CELLGOV_HLE_RETURN_WATCH_PATH` | debug | Write HLE watch records to a file. |
| `CELLGOV_STORE_WATCH` | debug | Watch guest stores in an address range. |
| `CELLGOV_STORE_WATCH_PATH` | debug | Write store-watch records to a file. |
| `CELLGOV_VALUE_SAMPLE` | debug | Sample guest values in an address range. |
| `CELLGOV_VALUE_SAMPLE_PATH` | debug | Write value samples to a file. |
| `CELLGOV_VALUE_SAMPLE_STRIDE` | debug | Set the value-sample stride. |
| `CELLGOV_NO_FIRMWARE_DIR` | test-only | Suppress the synthetic firmware-directory default. |
| `CELLGOV_OBS_NULL_SINK` | test-only | Discard observation output in a synthetic run. |
| `CELLGOV_PS3_MODEL` | test-only | Name the console's model for the live PS3 runner suite. |
| `CELLGOV_PS3_CFW` | test-only | Name the console's CFW for the live PS3 runner suite. |
| `CELLGOV_PS3_DEBUGGER` | test-only | State none or attached for the live PS3 runner suite. |
| `CELLGOV_RETAIN_SCRATCH` | test-only | Retain a scratch directory after a test. |
| `CELLGOV_REGENERATE` | test-only | Set to 1: each drift test writes the generated file it checks. |


## JSON output

`--format json` writes one document to stdout, with no ANSI and no
other output on that stream.

The store's read commands publish the versioned documents below. Their
field names are stable and each document carries `format_version`,
bumped only for a change a reader of the previous version could not
survive -- a new field is additive and leaves it alone.

`diff compare`, `diff observations` and `explore` also accept
`--format json`. Those documents are the runtime's own observation and
comparison records rather than a published API: they carry no
`format_version` and are not reproduced here.

`status`:

```json
{
  "format_version": 2,
  "store": "vfs",
  "store_bytes": 21474836480,
  "unreadable_paths": 0,
  "firmware": [
    {
      "version": "4.93",
      "entry_dir": "firmware/4.93",
      "record": ".cellgov/installs/firmware/4.93.install.toml",
      "pup_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "image_version": "0x0004009300000000",
      "modules": 370,
      "core_os": {
        "kernel": {
          "path": "core_os/lv2_kernel.self",
          "stored_sha256": "0000000000000000000000000000000000000000000000000000000000000000"
        },
        "files": [
          {
            "name": "lv1.self",
            "size": 1280160
          },
          {
            "name": "lv2_kernel.self",
            "size": 1586440
          }
        ]
      }
    }
  ],
  "titles": [
    {
      "title_id": "NPUA80001",
      "short_name": "flow",
      "display_name": "flOw",
      "base": {
        "version": "01.00",
        "version_key": "app_ver",
        "dir": "dev_hdd0/game/NPUA80001",
        "tree": "game",
        "distribution": "psn-hdd",
        "source_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
        "system_ver": "01.5000",
        "record": ".cellgov/installs/titles/NPUA80001/base.install.toml"
      },
      "ships_in_firmware": false,
      "updates": [
        {
          "version": "1.02",
          "version_key": "app_ver",
          "dir": "titles/NPUA80001/updates/1.02/game",
          "source_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
          "min_system_ver": "03.5500",
          "system_ver": "03.5500",
          "record": ".cellgov/installs/titles/NPUA80001/update-1.02.install.toml"
        }
      ],
      "anchors": [
        {
          "fw": "1.50",
          "game_ver": "base",
          "expect": "frontier",
          "reference": true,
          "recorded": true,
          "installed": true
        },
        {
          "fw": "4.93",
          "game_ver": "base",
          "expect": "frontier",
          "reference": false,
          "recorded": true,
          "installed": true
        }
      ]
    }
  ]
}
```

`firmware list`, `firmware show`:

```json
{
  "format_version": 2,
  "store": "vfs",
  "firmware": [
    {
      "version": "4.93",
      "entry_dir": "firmware/4.93",
      "record": ".cellgov/installs/firmware/4.93.install.toml",
      "pup_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "image_version": "0x0004009300000000",
      "modules": 370,
      "core_os": {
        "kernel": {
          "path": "core_os/lv2_kernel.self",
          "stored_sha256": "0000000000000000000000000000000000000000000000000000000000000000"
        },
        "files": [
          {
            "name": "lv1.self",
            "size": 1280160
          },
          {
            "name": "lv2_kernel.self",
            "size": 1586440
          }
        ]
      }
    }
  ]
}
```

`title list`, `title show`:

```json
{
  "format_version": 2,
  "store": "vfs",
  "titles": [
    {
      "title_id": "NPUA80001",
      "short_name": "flow",
      "display_name": "flOw",
      "base": {
        "version": "01.00",
        "version_key": "app_ver",
        "dir": "dev_hdd0/game/NPUA80001",
        "tree": "game",
        "distribution": "psn-hdd",
        "source_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
        "system_ver": "01.5000",
        "record": ".cellgov/installs/titles/NPUA80001/base.install.toml"
      },
      "ships_in_firmware": false,
      "updates": [
        {
          "version": "1.02",
          "version_key": "app_ver",
          "dir": "titles/NPUA80001/updates/1.02/game",
          "source_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
          "min_system_ver": "03.5500",
          "system_ver": "03.5500",
          "record": ".cellgov/installs/titles/NPUA80001/update-1.02.install.toml"
        }
      ],
      "anchors": [
        {
          "fw": "1.50",
          "game_ver": "base",
          "expect": "frontier",
          "reference": true,
          "recorded": true,
          "installed": true
        },
        {
          "fw": "4.93",
          "game_ver": "base",
          "expect": "frontier",
          "reference": false,
          "recorded": true,
          "installed": true
        }
      ]
    }
  ]
}
```

`firmware verify`, `title verify`:

```json
{
  "format_version": 2,
  "store": "vfs",
  "subject": "NPUA80001",
  "entries": [
    {
      "entry": "base",
      "matched": 128,
      "divergences": [
        {
          "path": "dev_hdd0/game/NPUA80001/USRDIR/EBOOT.BIN",
          "kind": "modified",
          "expected": "0000000000000000000000000000000000000000000000000000000000000000",
          "found": "0000000000000000000000000000000000000000000000000000000000000000"
        }
      ]
    }
  ],
  "clean": false
}
```

`firmware verify-pups`:

```json
{
  "format_version": 2,
  "pup_directory": "dumps/firmware",
  "present": [
    {
      "fw": "4.93",
      "pup_sha256": "0000000000000000000000000000000000000000000000000000000000000000",
      "size_bytes": 206197916,
      "image_version": "0x0000000000010b94",
      "path": "PS3UPDAT-4.93.PUP"
    }
  ],
  "missing": [
    {
      "fw": "1.94",
      "pup_sha256": "1111111111111111111111111111111111111111111111111111111111111111",
      "size_bytes": 125289664,
      "image_version": "0x0000000000001d56"
    }
  ],
  "mismatched": [
    {
      "subject": "PS3UPDAT-4.92.PUP",
      "kind": "sha256",
      "fw": "4.92",
      "expected": [
        "2222222222222222222222222222222222222222222222222222222222222222"
      ],
      "found": "3333333333333333333333333333333333333333333333333333333333333333"
    },
    {
      "subject": "damaged.PUP",
      "kind": "invalid-pup",
      "expected": [],
      "found": "4444444444444444444444444444444444444444444444444444444444444444",
      "reason": "PUP header is truncated"
    }
  ],
  "installed": [
    {
      "entry": "4.93",
      "matched": 370,
      "divergences": []
    }
  ],
  "clean": false
}
```

`firmware kernels`:

```json
{
  "format_version": 2,
  "store": "vfs",
  "vault": "vfs/.cellgov/keys/keys.toml",
  "entries": [
    {
      "version": "1.50",
      "state": "no_key",
      "detail": "an LV2 keyset for firmware 1.50 (the vault holds none)",
      "kernel_version": "1.50"
    },
    {
      "version": "2.76",
      "state": "not_unpacked",
      "detail": "update_files carries no CORE_OS_PACKAGE.pkg"
    },
    {
      "version": "3.60",
      "state": "not_installed"
    },
    {
      "version": "4.93",
      "state": "decrypted",
      "kernel_version": "4.93",
      "elf_bytes": 3145728,
      "elf_sha256": "0000000000000000000000000000000000000000000000000000000000000000"
    }
  ]
}
```

## `cellgov`

Deterministic PS3 oracle: install a PS3 game, boot it, and diff the result.

```console
$ cellgov title install dumps/NPUA80001/flow.pkg --rap dumps/NPUA80001/flow.rap
$ cellgov boot bench --title flow --fw 4.93
$ cellgov diff observations cellgov.json rpcs3.json
```

```
Usage: cellgov [OPTIONS] <COMMAND>
```

### `cellgov status`

What this machine holds, and which cells have an anchor.

```console
$ cellgov status
$ cellgov status --format json
```

```
Usage: cellgov status [OPTIONS]
```

### `cellgov firmware`

Installed PS3 system software.

```
Usage: cellgov firmware [OPTIONS] <COMMAND>
```

#### `cellgov firmware install`

Install system software from a PS3UPDAT.PUP.

```console
$ cellgov firmware install dumps/firmware/PS3UPDAT.PUP
$ cellgov firmware install dumps/firmware/PS3UPDAT.PUP --force --verbose
$ cellgov firmware install dumps/firmware/PS3UPDAT.PUP --kernel-only
```

```
Usage: cellgov firmware install [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | The PS3UPDAT.PUP to install. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--force` | -- | Replace the version that is already installed. |
| `--kernel-only` | -- | Add only the LV2 kernel and lv1.self to the entry this PUP already installed; its dev_flash tree stays as it is. |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

#### `cellgov firmware list`

Name every installed firmware version.

```console
$ cellgov firmware list
$ cellgov firmware list --format json
```

```
Usage: cellgov firmware list [OPTIONS]
```

#### `cellgov firmware show`

Report one installed version in full.

```console
$ cellgov firmware show 4.93
```

```
Usage: cellgov firmware show [OPTIONS] <VERSION>
```

| Argument | Description |
| --- | --- |
| `VERSION` | Version key of a `firmware/<key>/` entry. Required. |

#### `cellgov firmware verify`

Re-hash an installed version against its manifest and record.

```console
$ cellgov firmware verify 4.93
$ cellgov firmware verify 4.93 --format json
```

```
Usage: cellgov firmware verify [OPTIONS] <VERSION>
```

| Argument | Description |
| --- | --- |
| `VERSION` | Version key of a `firmware/<key>/` entry. Required. |

```
Exit codes:
  0   every recorded artefact matched
  4   the tree diverged from what its record holds
```

#### `cellgov firmware verify-pups`

Verify a directory of PUP files against the LV2 archive.

```console
$ cellgov firmware verify-pups dumps/firmware
```

```
Usage: cellgov firmware verify-pups [OPTIONS] <DIR>
```

| Argument | Description |
| --- | --- |
| `DIR` | Directory that holds the PUP files. Required. |

```
Exit codes:
  0   every archive PUP and every installed tree whose PUP hash names an archive row matched
  4   a PUP was missing or mismatched, or one of those installed trees diverged
```

#### `cellgov firmware kernels`

Refresh the operator-local LV2 kernel coverage report under `<store>/.cellgov/firmware-kernel-coverage.json`.

```console
$ cellgov firmware kernels
$ cellgov firmware kernels --format json
```

```
Usage: cellgov firmware kernels [OPTIONS]
```

```
Exit codes particular to this command:
  41  a stored kernel yielded no ELF for a reason other than a missing key
```

#### `cellgov firmware uninstall`

Remove an installed firmware version.

```console
$ cellgov firmware uninstall 4.93 --dry-run
$ cellgov firmware uninstall 4.93 --verify
```

```
Usage: cellgov firmware uninstall [OPTIONS] <VERSION>
```

| Argument | Description |
| --- | --- |
| `VERSION` | Version key of a `firmware/<key>/` entry. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--verify` | -- | Re-hash the installed tree against its manifest and record first. |
| `--force` | -- | Remove it even though a committed anchor names it, or though `--verify` found the tree diverged. |
| `--dry-run` | -- | Print the removal plan and stop. |

### `cellgov title`

Installed games and their updates.

```
Usage: cellgov title [OPTIONS] <COMMAND>
```

#### `cellgov title install`

Install a base title from a PKG or a decrypted disc image.

```console
$ cellgov title install dumps/NPUA80001/flow.pkg --rap dumps/NPUA80001/flow.rap
$ cellgov title install dumps/BCES00664/wipeout.iso
```

```
Usage: cellgov title install [OPTIONS] <PKG|ISO>
```

| Argument | Description |
| --- | --- |
| `PKG\|ISO` | A PKG or a decrypted ISO; the container kind is read from the file. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--rap` | `PATH` | RAP for a license-1/2 NPDRM title. |
| `--force` | -- | Replace an existing install of this title. |
| `--no-firmware` | -- | Leave the system software a disc image ships uninstalled and unrecorded, instead of registering it as the firmware entry the title was certified against. |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

#### `cellgov title install-update`

Install a GD/HG update PKG over an installed base.

```console
$ cellgov title install-update dumps/NPUA80068/sshd-1.02.pkg
```

```
Usage: cellgov title install-update [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | The container to install. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--force` | -- | Replace what is already installed there. |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

#### `cellgov title list`

Name every installed title, its base, and its updates.

```console
$ cellgov title list
$ cellgov title list --format json
```

```
Usage: cellgov title list [OPTIONS]
```

#### `cellgov title show`

Report one installed title in full.

```console
$ cellgov title show NPUA80001
```

```
Usage: cellgov title show [OPTIONS] <TITLE_ID>
```

| Argument | Description |
| --- | --- |
| `TITLE_ID` | Title id of a store entry. Required. |

#### `cellgov title verify`

Re-hash an installed title against its records.

```console
$ cellgov title verify NPUA80001
$ cellgov title verify NPUA80068 --ver 1.02
```

```
Usage: cellgov title verify [OPTIONS] <TITLE_ID>
```

| Argument | Description |
| --- | --- |
| `TITLE_ID` | Title id of a store entry. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--ver` | `V` | Check this version alone: `base`, or an update version key. |

```
Exit codes:
  0   every recorded artefact matched
  4   the tree diverged from what its record holds
```

#### `cellgov title uninstall`

Remove an installed title, or one of its versions.

```console
$ cellgov title uninstall NPUA80001 --all --dry-run
$ cellgov title uninstall NPUA80068 --ver 1.02
```

```
Usage: cellgov title uninstall [OPTIONS] <TITLE_ID>
```

| Argument | Description |
| --- | --- |
| `TITLE_ID` | Title id to remove. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--ver` | `V` | Remove one version alone: `base`, or an update version key. |
| `--updates` | -- | Remove every installed update, keeping the base. |
| `--all` | -- | Remove every update and the base. |
| `--verify` | -- | Re-hash the live tree against the install record first. |
| `--keep-rap` | -- | Leave the RAP in exdata; another title may share it. |
| `--force` | -- | Remove even when `--verify` finds a modified tree. |
| `--dry-run` | -- | Print the removal plan and stop. |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

### `cellgov keys`

The operator's key vault.

```
Usage: cellgov keys [OPTIONS] <COMMAND>
```

#### `cellgov keys show`

Inventory of the vault a decrypt would read.

```console
$ cellgov keys show
```

```
Usage: cellgov keys show [OPTIONS] [PATH]
```

| Argument | Description |
| --- | --- |
| `PATH` | Read this vault instead of the configured one. |

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

```
Exit codes particular to this command:
  40  the vault loaded, but a decrypt path would find a key missing
```

#### `cellgov keys import`

Normalize a keys file or directory into the store's vault.

```console
$ cellgov keys import dumps/keys/
$ cellgov keys import dumps/keys/keys.toml --replace
```

```
Usage: cellgov keys import [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | Keys file or directory to read. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--replace` | -- | Drop the vault already installed instead of merging into it. |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

#### `cellgov keys remove`

Delete the store's vault.

```console
$ cellgov keys remove
```

```
Usage: cellgov keys remove [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `DIR` | Store root (default: the directory enclosing the PS3 VFS root). |

### `cellgov self`

Operations on a SELF outside the store.

```
Usage: cellgov self [OPTIONS] <COMMAND>
```

#### `cellgov self decrypt`

Write a SELF's plaintext ELF to a file.

```console
$ cellgov self decrypt vfs/dev_flash/sys/external/liblv2.sprx --output liblv2.elf
```

```
Usage: cellgov self decrypt [OPTIONS] <SELF>
```

| Argument | Description |
| --- | --- |
| `SELF` | The SELF to decrypt. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `PATH` | Where to write the plaintext ELF (default: alongside the input). |
| `--rap` | `PATH` | Use this RAP instead of the one under the VFS root. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

### `cellgov boot`

Boot a title through the deterministic runtime.

```
Usage: cellgov boot [OPTIONS] <COMMAND>
```

```
Firmware selection:
  --fw names an installed version and outranks the record. Without it,
  a disc title boots the firmware its install record says it shipped
  with. When the store does not hold that version, it refuses by name.
  Any other title, and a disc whose record names none, boots the only
  installed firmware. With none or several installed, the store
  refuses. A disc record names none when:
    - the disc carried no update package;
    - the install declined it;
    - the record is older than the field.
  Nothing prompts. --firmware-dir names a tree outside the store and
  marks the run unmanaged.
```

#### `cellgov boot run`

Boot a title and report where it stopped.

```console
$ cellgov boot run --title flow --fw 4.93
$ cellgov boot run --title sshd --fw 4.93 --max-steps 200000 --prescan
$ cellgov boot run --title wipeout --fw 4.93 --trace --save-state-trace wipeout.state
```

```
Usage: cellgov boot run [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>> [ELF]
```

| Argument | Description |
| --- | --- |
| `ELF` | Boot this executable instead of the one the composition resolves. |

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Retire at most this many steps. Default `100000`. |
| `--budget` | `N` | Simulated-time budget for the run. |
| `--trace` | -- | Emit the binary trace stream. |
| `--profile` | -- | Report per-opcode execution counts. |
| `--profile-pairs` | -- | Report the hottest consecutive opcode pairs. |
| `--state-hash-census` | -- | Count the PPU states the run passes through and how many share a state hash. Holds 32 bytes per dispatched instruction until the run ends. |
| `--strict-reserved` | -- | Fault on a read of a reserved region instead of serving zeroes. |
| `--prescan` | -- | Scan the title for unimplemented opcodes before booting. |
| `--dump-at-pc` | `HEX` | Dump PPU state each time this guest PC retires. |
| `--dump-skip` | `N` | Skip this many `--dump-at-pc` hits before dumping. Default `0`. |
| `--dump-mem-boot` | `HEX[,HEX]` | Guest addresses to dump once the image is loaded. |
| `--dump-mem-fault` | `HEX[:LEN][,...]` | Guest ranges to dump if the run faults. |
| `--patch-byte` | `ADDR=VALUE[,...]` | Bytes to overwrite in the loaded image before the first step. A page of a read-only segment refuses them. |
| `--save-observation` | `PATH` | Write the run's observation JSON here. |
| `--observation-manifest` | `PATH` | Checkpoint manifest naming the regions the observation covers. |
| `--save-boot-summary` | `PATH` | Write the run's boot summary JSON here. |
| `--save-state-trace` | `PATH` | Write the run's state trace here. |
| `--save-spu-local-store` | `PATH` | Write one SPU unit's local store and PC here when the run stops. |
| `--spu-unit` | `ID` | The SPU unit --save-spu-local-store captures, when the run holds several. |
| `--save-operand-profile` | `PATH` | Count every retired PPU instruction by its operand classes, fused halves included, and write the ranking JSON here. |
| `--guest-arg` | `VALUE` | One guest argv entry; repeat for more. Values may spell a flag. |
| `--ppu-shadow` | `PASSES` | The predecode passes of the instruction shadow that the primary PPU thread and each thread the guest creates before its first process spawn fetch through. Every choice must run the guest the same way. One of `off`, `quickened`, `fused`. Default `fused`. |
| `--no-trivial-commit` | -- | Commit every step through the full commit path. The guest must run the same way. |
| `--skip-module-start` | -- | Run no firmware module's module_start in the boot process. |
| `--force-system-authid` | -- | Serve the system-class bdj.self program authority id instead of the one the title's SELF names. |
| `--prx-base` | `HEX` | Load the firmware module set at this 64K-aligned base inside the main region, instead of the first 64K page past the title image. A spawned child's firmware set loads at the same base. |
| `--disable-module-start-hle-stubs` | -- | Run the LLE path of each module_start the boot stubs to CELL_OK. |

```
Exit codes particular to this command:
  10  the guest faulted
  11  the step cap was reached before the checkpoint
  12  simulated time ran out before a terminal state
  13  the run completed but lost a syscall-wake response
  14  a --save-observation or --save-boot-summary artifact could not
      be produced
```

#### `cellgov boot bench`

Boot a title several times and gate the set against its anchor.

```console
$ cellgov boot bench --title flow --fw 4.93
$ cellgov boot bench --title wipeout --fw 4.93 --runs 5 --no-anchor-check
$ cellgov boot bench --all --runs 1
```

```
Usage: cellgov boot bench [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>|--all>
```

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Step cap; defaults to the cap the anchor was recorded at. |
| `--budget` | `N` | Simulated-time budget for the run. |
| `--checkpoint` | `process-exit\|first-rsx-write\|pc=0xADDR` | Stop condition, overriding the manifest's. |
| `--prescan` | -- | Scan the title for unimplemented opcodes before booting. |
| `--strict-reserved` | -- | Fault on a read of a reserved region instead of serving zeroes. |
| `--guest-arg` | `VALUE` | One guest argv entry; repeat for more. Values may spell a flag. |
| `--save-state-trace` | `PATH` | Write the run's state trace here. It records a state hash per step, which makes the run a divergence diagnostic instead of a throughput measurement. |
| `--save-load-profile` | `PATH` | Write the run's load-path profile here as JSON. It counts the loads the store buffer answers and the regions each load site reads. A profiled run is slower, so its wall time measures nothing. |
| `--run-index` | `N` | Index this measurement reports on its `BENCH_RESULT` line. A run set stamps each of its children. |
| `--skip-module-start` | -- | Run no firmware module's module_start in the boot process. |
| `--force-system-authid` | -- | Serve the system-class bdj.self program authority id instead of the one the title's SELF names. |
| `--prx-base` | `HEX` | Load the firmware module set at this 64K-aligned base inside the main region, instead of the first 64K page past the title image. A spawned child's firmware set loads at the same base. |
| `--disable-module-start-hle-stubs` | -- | Run the LLE path of each module_start the boot stubs to CELL_OK. |
| `--all` | -- | Gate every declared cell of every registry title, one after another; `--fw` / `--game-ver` narrow the cells. |
| `--no-anchor-check` | -- | Drop the anchor gate for a measurement-only run. |
| `--runs` | `N` | Subprocess measurements to take. With `1` the determinism gate compares nothing, and the set reports that. Default `3`. |
| `--strict-perf` | -- | Fail when the runs reach no throughput verdict. Use it only on a host that runs nothing else; elsewhere the spread measures the host. |

```
Exit codes particular to this command:
  15  --strict-perf is set and the run set reaches no throughput
      verdict

With --all, every declared cell of every registry title runs in turn,
one summary line each, and the status is the worst cell's: 3 when a
set broke determinism, 5 when a cell moved off its anchor, 4 when a
cell's boot failed, 15 as above, 1 when a declared cell has no anchor
or no cell ran at all. A cell the registry declares pending, or whose
firmware or dump is not installed, is reported by name and gates
nothing.
```

#### `cellgov boot bench-once`

One bench measurement, with no run set around it and no anchor gate.

```console
$ cellgov boot bench-once --title flow --fw 4.93 --max-steps 50000
```

```
Usage: cellgov boot bench-once [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Step cap; defaults to the cap the anchor was recorded at. |
| `--budget` | `N` | Simulated-time budget for the run. |
| `--checkpoint` | `process-exit\|first-rsx-write\|pc=0xADDR` | Stop condition, overriding the manifest's. |
| `--prescan` | -- | Scan the title for unimplemented opcodes before booting. |
| `--strict-reserved` | -- | Fault on a read of a reserved region instead of serving zeroes. |
| `--guest-arg` | `VALUE` | One guest argv entry; repeat for more. Values may spell a flag. |
| `--save-state-trace` | `PATH` | Write the run's state trace here. It records a state hash per step, which makes the run a divergence diagnostic instead of a throughput measurement. |
| `--save-load-profile` | `PATH` | Write the run's load-path profile here as JSON. It counts the loads the store buffer answers and the regions each load site reads. A profiled run is slower, so its wall time measures nothing. |
| `--run-index` | `N` | Index this measurement reports on its `BENCH_RESULT` line. A run set stamps each of its children. |
| `--skip-module-start` | -- | Run no firmware module's module_start in the boot process. |
| `--force-system-authid` | -- | Serve the system-class bdj.self program authority id instead of the one the title's SELF names. |
| `--prx-base` | `HEX` | Load the firmware module set at this 64K-aligned base inside the main region, instead of the first 64K page past the title image. A spawned child's firmware set loads at the same base. |
| `--disable-module-start-hle-stubs` | -- | Run the LLE path of each module_start the boot stubs to CELL_OK. |

### `cellgov diff`

Compare two runs.

```
Usage: cellgov diff [OPTIONS] <COMMAND>
```

#### `cellgov diff compare`

Run a scenario or manifest and compare it against a baseline.

```console
$ cellgov diff compare fairness
$ cellgov diff compare fairness --save-baseline fairness.baseline.json
$ cellgov diff compare fairness --against-baseline fairness.baseline.json --mode strict
```

```
Usage: cellgov diff compare [OPTIONS] <scenario|manifest.toml>
```

| Argument | Description |
| --- | --- |
| `scenario\|manifest.toml` | A scenario name, or a comparison manifest. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--mode` | `MODE` | How strictly the two sides must agree. One of `strict`, `memory`, `events`, `prefix`. Default `memory`. |
| `--save-baseline` | `PATH` | Record the scenario's observation here instead of comparing. |
| `--against-baseline` | `PATH` | Compare the scenario against this recorded baseline. |
| `--observations-dir` | `DIR` | Compare every observation in this directory; manifest targets only. |

```
Exit codes:
  0   the two runs agreed and no comparison diverged, or a plain run's
      manifest names no scenario this runner has (reported UNSUPPORTED)
  1   neither run produced an observation, a file failed to load or
      save, a baseline flag was given a manifest this runner cannot
      run, the comparison found a divergence, or with
      --observations-dir the baselines disagreed with each other
      (UNSETTLED_ORACLE)
  3   the two runs that had to reproduce each other disagreed, on a
      field or on whether an observation exists at all

Exit codes particular to this command:
  32  the two sides hold state hashes of two schemes and every other
      compared field agreed, so the hashes were not compared
```

#### `cellgov diff observations`

Diff two saved observation JSONs.

```console
$ cellgov diff observations cellgov.json rpcs3.json
```

```
Usage: cellgov diff observations [OPTIONS] <A.json> <B.json>
```

| Argument | Description |
| --- | --- |
| `A.json` | First observation JSON. Required. |
| `B.json` | Second observation JSON. Required. |

```
Exit codes particular to this command:
  32  the two observations hold state hashes of two schemes and no
      compared field diverged, so the hashes were not compared
```

#### `cellgov diff diverge`

Report where two state captures first disagree.

```console
$ cellgov diff diverge cellgov.state rpcs3.state
```

```
Usage: cellgov diff diverge [OPTIONS] <A.state> <B.state>
```

| Argument | Description |
| --- | --- |
| `A.state` | First state capture. Required. |
| `B.state` | Second state capture. Required. |

```
Exit codes particular to this command:
  31  a trace failed to decode, so nothing past the cut was compared
  32  the two traces hold state hashes of two schemes, so no record was
      compared
```

#### `cellgov diff zoom`

Show one step's register-level diff between two zoom captures.

```console
$ cellgov diff zoom cellgov.zoom.state rpcs3.zoom.state 0x1f4
```

```
Usage: cellgov diff zoom [OPTIONS] <A.zoom.state> <B.zoom.state> <STEP>
```

| Argument | Description |
| --- | --- |
| `A.zoom.state` | First zoom capture. Required. |
| `B.zoom.state` | Second zoom capture. Required. |
| `STEP` | Step to zoom into; `0x` for hex. With --unit, the SPU's own step. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--unit` | `ID` | Zoom into this SPU unit's snapshot instead of the PPU's. |

```
Exit codes particular to this command:
  30  neither window covers the requested step
  31  a zoom trace failed to decode
```

### `cellgov explore`

Explore a scenario's schedule space.

```console
$ cellgov explore fairness
$ cellgov explore dma --format json
```

```
Usage: cellgov explore [OPTIONS] <SCENARIO>
       cellgov explore <COMMAND>
```

| Argument | Description |
| --- | --- |
| `SCENARIO` | Scenario to explore. Required. |

#### `cellgov explore micro`

Explore an LV2-driven micro-test.

```console
$ cellgov explore micro barrier_wakeup
$ cellgov explore micro mailbox_roundtrip --observations-dir observations/
```

```
Usage: cellgov explore micro [OPTIONS] <NAME>
```

| Argument | Description |
| --- | --- |
| `NAME` | Micro-test name. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--observations-dir` | `DIR` | Compare each schedule against the observations here. |

#### `cellgov explore title`

Explore a window of a composed title boot.

```console
$ cellgov explore title --title flow --fw 1.50
$ cellgov explore title --title sshd --fw 4.93 --start-step 20000
$ cellgov explore title --title wipeout --fw 4.93 --max-schedules 32 --format json
```

```
Usage: cellgov explore title [OPTIONS] <--title <NAME>|--content-id <ID>|--title-manifest <PATH>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--title` | `NAME` | Short name from the title registry. |
| `--content-id` | `ID` | Content id (serial) from the title registry. |
| `--title-manifest` | `PATH` | A title manifest outside the registry. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |
| `--max-steps` | `N` | Retired-instruction cap for the whole boot, the window included; defaults to the cap the cell's anchor was recorded at. |
| `--max-schedules` | `N` | Explore at most this many alternate schedules. Default `256`. |
| `--max-steps-per-run` | `N` | Take at most this many runtime steps per replayed schedule. Default `10000`. |
| `--start-step` | `N` | Open the window after this many runtime steps. Without it and without --start-pc, the window opens at the first step two units are runnable at. |
| `--start-pc` | `HEX` | Open the window once a step yields at this guest PC. A PC reached inside a batch never matches. |

```
Exit codes particular to this command:
  20  the model refused a schedule it was asked to explore: a refused
      commit, or a refused step. The cell's own first-rsx-write
      checkpoint is not one of them.
  21  the window never opened: the boot reached a terminal state, a
      cap, a refusal or a fault before the start condition
  22  a schedule the exploration ran ended in a guest fault. Distinct
      from 20: the guest's own step failed rather than the model
      declining one. A refusal outranks it.
  23  the window holds a spawn whose staged init pass no exploration
      runs, so the search answers for none of it. Nothing is wrong with
      the model; start the window after the spawn or end it before.

A schedule-sensitive window -- two schedules that both ran themselves
out committed different memory -- takes the shared status 1. A cap the
caller set, and a window whose units all blocked, report inconclusive
and exit 0.
```

### `cellgov scenario`

Run a synthetic SPU/PPU scenario.

```
Usage: cellgov scenario [OPTIONS] <COMMAND>
```

#### `cellgov scenario list`

Name every synthetic scenario.

```console
$ cellgov scenario list
```

```
Usage: cellgov scenario list [OPTIONS]
```

#### `cellgov scenario run`

Run one scenario and print its report.

```console
$ cellgov scenario run fairness
```

```
Usage: cellgov scenario run [OPTIONS] <NAME>
```

| Argument | Description |
| --- | --- |
| `NAME` | Scenario name. Required. |

#### `cellgov scenario dump`

Run one scenario and print every trace record.

```console
$ cellgov scenario dump dma
```

```
Usage: cellgov scenario dump [OPTIONS] <NAME>
```

| Argument | Description |
| --- | --- |
| `NAME` | Scenario name. Required. |

### `cellgov ps3`

Run a microtest on a retail PS3 and capture what it observes.

```
Usage: cellgov ps3 [OPTIONS] <COMMAND>
```

#### `cellgov ps3 status`

Read the console's identity and check it against the claimed profile.

```console
$ cellgov ps3 status --host 192.0.2.2 --profile my-console --model CECH-2001A --cfw EvilNAT --debugger none
```

```
Usage: cellgov ps3 status [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--profile` | `NAME` | The console profile this run claims (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--model` | `MODEL` | The console's model, which the status page does not state. |
| `--cfw` | `CFW` | The CFW name and build, which the status page does not state. |
| `--debugger` | `DEBUGGER` | Whether a debugger holds the console. One of `none`, `attached`. |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 deploy`

Copy a packaged microtest to the console.

```console
$ cellgov ps3 deploy --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml
```

```
Usage: cellgov ps3 deploy [OPTIONS] <--manifest <FILE>|--case <ID>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--profile` | `NAME` | The console profile this run claims (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--model` | `MODEL` | The console's model, which the status page does not state. |
| `--cfw` | `CFW` | The CFW name and build, which the status page does not state. |
| `--debugger` | `DEBUGGER` | Whether a debugger holds the console. One of `none`, `attached`. |
| `--manifest` | `FILE` | The microtest's manifest.toml. The command refuses a family manifest. |
| `--case` | `ID` | The ID of a microtest or a family case in the workspace suite. |
| `--reclaim` | -- | Empty an occupied game directory before the deploy; asks first, and --yes answers. |
| `--wait-cool` | -- | Wait for a hot console to cool below the profiles file's floor instead of refusing. |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 run`

Start the deployed test and wait for its result.

```console
$ cellgov ps3 run --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml
```

```
Usage: cellgov ps3 run [OPTIONS] <--manifest <FILE>|--case <ID>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--profile` | `NAME` | The console profile this run claims (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--model` | `MODEL` | The console's model, which the status page does not state. |
| `--cfw` | `CFW` | The CFW name and build, which the status page does not state. |
| `--debugger` | `DEBUGGER` | Whether a debugger holds the console. One of `none`, `attached`. |
| `--manifest` | `FILE` | The microtest's manifest.toml. The command refuses a family manifest. |
| `--case` | `ID` | The ID of a microtest or a family case in the workspace suite. |
| `--poll-ms` | `N` | The wait between polls for the result, in milliseconds (default: 500). |
| `--wait-cool` | -- | Wait for a hot console to cool below the profiles file's floor instead of refusing. |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 fetch`

Copy the result file to this machine.

```console
$ cellgov ps3 fetch --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml --out frame.bin
```

```
Usage: cellgov ps3 fetch [OPTIONS] --out <FILE> <--manifest <FILE>|--case <ID>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--profile` | `NAME` | The console profile this run claims (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--model` | `MODEL` | The console's model, which the status page does not state. |
| `--cfw` | `CFW` | The CFW name and build, which the status page does not state. |
| `--debugger` | `DEBUGGER` | Whether a debugger holds the console. One of `none`, `attached`. |
| `--manifest` | `FILE` | The microtest's manifest.toml. The command refuses a family manifest. |
| `--case` | `ID` | The ID of a microtest or a family case in the workspace suite. |
| `--out` | `FILE` | Where to write the result file. Required. |
| `--wait-cool` | -- | Wait for a hot console to cool below the profiles file's floor instead of refusing. |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 cleanup`

Remove the package and the result from the console.

```console
$ cellgov ps3 cleanup --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml
```

```
Usage: cellgov ps3 cleanup [OPTIONS] <--manifest <FILE>|--case <ID>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--profile` | `NAME` | The console profile this run claims (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--model` | `MODEL` | The console's model, which the status page does not state. |
| `--cfw` | `CFW` | The CFW name and build, which the status page does not state. |
| `--debugger` | `DEBUGGER` | Whether a debugger holds the console. One of `none`, `attached`. |
| `--manifest` | `FILE` | The microtest's manifest.toml. The command refuses a family manifest. |
| `--case` | `ID` | The ID of a microtest or a family case in the workspace suite. |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 capture`

Deploy, run, fetch and clean up, writing a committed capture.

```console
$ cellgov ps3 capture --model CECH-2001A --cfw EvilNAT --debugger none --manifest my_probe/manifest.toml --harness-revision 0123abcd
```

```
Usage: cellgov ps3 capture [OPTIONS] --harness-revision <SHA> <--manifest <FILE>|--case <ID>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--profile` | `NAME` | The console profile this run claims (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--model` | `MODEL` | The console's model, which the status page does not state. |
| `--cfw` | `CFW` | The CFW name and build, which the status page does not state. |
| `--debugger` | `DEBUGGER` | Whether a debugger holds the console. One of `none`, `attached`. |
| `--manifest` | `FILE` | The microtest's manifest.toml. The command refuses a family manifest. |
| `--case` | `ID` | The ID of a microtest or a family case in the workspace suite. |
| `--harness-revision` | `SHA` | The harness revision the capture records; the runner reads no git. Required. |
| `--out` | `DIR` | The capture directory (default: ps3/PROFILE/ beside the manifest, and ps3/PROFILE/CASE/ for a family case). |
| `--poll-ms` | `N` | The wait between polls for the result, in milliseconds (default: 500). |
| `--reclaim` | -- | Empty an occupied game directory before the deploy; asks first, and --yes answers. |
| `--keep-deployed` | -- | Leave the package on the console after the capture. |
| `--recapture` | -- | Replace a committed capture; needs --reason. |
| `--reason` | `TEXT` | Why this capture replaces the committed one; the provenance records it. |
| `--wait-cool` | -- | Wait for a hot console to cool below the profiles file's floor instead of refusing. |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 convert`

Convert a fetched frame into an observation, offline.

```console
$ cellgov ps3 convert --frame frame.bin --manifest my_probe/manifest.toml --profile my-console
```

```
Usage: cellgov ps3 convert [OPTIONS] --frame <FILE> --manifest <FILE>
```

| Option | Value | Description |
| --- | --- | --- |
| `--frame` | `FILE` | The fetched CGOV frame. Required. |
| `--manifest` | `FILE` | The microtest's manifest.toml. Required. |
| `--profile` | `NAME` | The console profile the capture ran under (default: CELLGOV_PS3_PROFILE). |
| `--profiles` | `FILE` | The profiles file (default: tests/micro/console_profiles.toml under the workspace root). |
| `--out` | `FILE` | Where to write the observation (default: stdout). |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 unlock`

Remove a stale lease on a console.

```console
$ cellgov ps3 unlock --host 192.0.2.2
```

```
Usage: cellgov ps3 unlock [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

#### `cellgov ps3 peek`

Read words of console memory through webMAN's peek pages, as TSV.

```console
$ cellgov ps3 peek --space lv1 --width 1 --address 0x374000 --out gate.tsv
```

```
Usage: cellgov ps3 peek [OPTIONS] --space <SPACE> --width <N> --address <ADDR[,ADDR...]>
```

| Option | Value | Description |
| --- | --- | --- |
| `--host` | `HOST` | The console (default: CELLGOV_PS3_HOST). |
| `--space` | `SPACE` | The memory to read: lv1 (the hypervisor) or lv2 (the kernel). Required. |
| `--width` | `N` | The bytes of each word: 1, 2, 4 or 8. Required. |
| `--address` | `ADDR[,ADDR...]` | Each word's address, 0x hex, separated by commas. Required. |
| `--reads` | `N` | The reads of each page (default: 2). |
| `--out` | `FILE` | Where to write the TSV (default: stdout). |

```
Exit codes particular to this command:
  50  refused before changing the console: a lease, a stale result, a profile
      the console fails, an occupied game directory, an existing capture, a
      hot console, a full /dev_hdd0, a probe whose PPU code holds a UART or gamepad call number,
      a run or fetch of a test that is not the deployed one,
      a wait in the console queue that ran out, a peek of a range the crash ledger lists,
      an lv1 peek not wholly below the recorded end of lv1 RAM, or, while no capture
      records that end, an lv1 peek of a page no committed lv1 capture names
  51  the console did not answer as the protocol requires, or is down
  52  the test left no result within the manifest's budget
  53  the fetched bytes are not one whole CGOV frame
  54  the capture succeeded, but cleanup left something on the console
```

### `cellgov dev`

Maintainer tooling.

```
Usage: cellgov dev [OPTIONS] <COMMAND>
```

#### `cellgov dev disasm`

Disassemble a guest ELF at a virtual address.

```console
$ cellgov dev disasm vfs/dev_hdd0/game/NPUA80001/USRDIR/EBOOT.BIN --vaddr 0x10381ce8
$ cellgov dev disasm dumps/flow.elf --vaddr 0x10000 --count 64 --symbolize
```

```
Usage: cellgov dev disasm [OPTIONS] --vaddr <HEX> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Guest ELF, PRX, or SELF. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--vaddr` | `HEX` | Virtual address to start at; must be 4-byte aligned. Required. |
| `--count` | `N` | Instruction count. Default `16`. |
| `--symbolize` | -- | Build the OPD function map and annotate branch targets. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.

Exit codes particular to this command:
  20   at least one word decoded to no instruction
  141  stdout was closed by a downstream reader
```

#### `cellgov dev spu-disasm`

Disassemble an SPU image: an SPU ELF, one embedded in another file, or a raw local-store image.

```console
$ cellgov dev spu-disasm dumps/EBOOT.BIN
$ cellgov dev spu-disasm dumps/EBOOT.BIN --image 3 --count 64
$ cellgov dev spu-disasm dumps/job.bin --raw --skip 30 --base 4000
```

```
Usage: cellgov dev spu-disasm [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | SPU ELF, a file holding SPU ELFs, a SELF, or a raw image. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--image` | `N` | Disassemble the Nth SPU ELF found in the file, from 0. |
| `--raw` | -- | Read the file as a raw local-store image. |
| `--base` | `HEX` | Local-store address a raw image loads at. Default `0`. |
| `--skip` | `HEX` | Bytes at the start of a raw file that are not the image. Default `0`. |
| `--lsa` | `HEX` | Local-store address to start at; defaults to the ELF entry, or --base for a raw image. |
| `--count` | `N` | Instruction count. Default `16`. |

```
Input:
  An SPU ELF is disassembled from its entry point, or from --lsa. A file
  that holds SPU ELFs inside it (a PPU executable or PRX) lists them;
  --image N picks one. A local-store capture that boot run
  --save-spu-local-store wrote is disassembled from the unit's PC, or from
  --lsa. --raw reads the file, past --skip bytes, as a local-store image
  placed at --base.

SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.

Exit codes particular to this command:
  20   at least one word is no instruction the CBE runs
  141  stdout was closed by a downstream reader
```

#### `cellgov dev spu-census`

Count the SPU instruction words of installed titles by mnemonic and decoder class.

```console
$ cellgov dev spu-census --all
$ cellgov dev spu-census --title flow --format json
```

```
Usage: cellgov dev spu-census [OPTIONS] <--all|--title <NAME>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Every title in the registry. |
| `--title` | `NAME` | One title, by short name. |

```
Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as skipped. Each SPU ELF found in them is
  counted once, however many files hold it: the words of its executable
  PT_LOAD segments. A title that ships inside the firmware is skipped.

SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

#### `cellgov dev ppu-census`

Count the PPU instruction words of installed titles by architectural unit and by what CellGov does with each.

```console
$ cellgov dev ppu-census --all
$ cellgov dev ppu-census --title flow --format json
```

```
Usage: cellgov dev ppu-census [OPTIONS] <--all|--title <NAME>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Every title in the registry. |
| `--title` | `NAME` | One title, by short name. |

```
Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as unread. Each PPU ELF found is counted once,
  however many files hold it: the words of its executable sections, or of
  its executable PT_LOAD segments when it has no section table. A title
  that ships inside the firmware is skipped.

Counts:
  Each word is counted under its architectural unit, as the PPU reference
  set names units: implemented (it decodes and CellGov runs it), refused
  (it decodes and every execution faults, by fault class), or not
  recognized (the decoder rejects it). --format json prints the census
  record that dev ppu-coverage-gen reads from docs/ppu_census.json.

SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

#### `cellgov dev ppu-coverage-gen`

Regenerate `docs/ppu_coverage.md` from the tracked PPU evidence.

```console
$ cellgov dev ppu-coverage-gen
```

```
Usage: cellgov dev ppu-coverage-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--census` | `PATH` | The census record to read. Default `docs/ppu_census.json`. |
| `--output` | `PATH` | The coverage table to write. Default `docs/ppu_coverage.md`. |

#### `cellgov dev prx-imports`

Print a PRX or executable's import table.

```console
$ cellgov dev prx-imports vfs/dev_flash/sys/external/libsysmodule.sprx
$ cellgov dev prx-imports dumps/EBOOT.BIN --module cellGcmSys
```

```
Usage: cellgov dev prx-imports [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | A `.prx`, `.sprx`, or title executable. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--at` | `HEX` | Show only the import whose stub sits at this file-relative address. |
| `--module` | `NAME` | Show only imports from this module. |
| `--save-elf` | `PATH` | Write the decrypted plaintext ELF here. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

#### `cellgov dev funcs`

Print the OPD-derived function map for an ELF or PRX.

```console
$ cellgov dev funcs vfs/dev_flash/sys/external/liblv2.sprx
$ cellgov dev funcs dumps/EBOOT.BIN --json
```

```
Usage: cellgov dev funcs [OPTIONS] <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Guest ELF, PRX, or SELF. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--json` | -- | Emit the map as JSON instead of a table. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

#### `cellgov dev lv2-discover`

Locate the syscall dispatch table in a decrypted LV2 kernel.

```console
$ cellgov dev lv2-discover ../cellgov-output/lv2_kernel-3.55.elf
$ cellgov dev lv2-discover ../cellgov-output/lv2_kernel-3.55.elf --format json
```

```
Usage: cellgov dev lv2-discover [OPTIONS] <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted LV2 kernel ELF, or an SCE wrapper in a decrypt build. Required. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

#### `cellgov dev lv2-census`

Emit the LV2 census rows for one firmware version.

```console
$ cellgov dev lv2-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192
$ cellgov dev lv2-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --replace-version
```

```
Usage: cellgov dev lv2-census [OPTIONS] --fw <VERSION> --pup-sha256 <SHA256> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted kernel ELF, or a SELF the configured vault can open. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--fw` | `VERSION` | Select the firmware version from `pup.tsv`. Required. |
| `--pup-sha256` | `SHA256` | Use the source PUP's SHA-256 from `pup.tsv`. Required. |
| `--output-dir` | `DIR` | Write the archive rows to this directory. Default `docs/lv2`. |
| `--replace-version` | -- | Replace all rows for this firmware with rows from the selected PUP. |

#### `cellgov dev hypercall-census`

Emit the LV1 hypercall site rows of one LV2 kernel.

```console
$ cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192
$ cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../hypercall-census
```

```
Usage: cellgov dev hypercall-census [OPTIONS] --fw <VERSION> --pup-sha256 <SHA256> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted kernel ELF, or a SELF the configured vault can open. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--fw` | `VERSION` | Select the firmware version from `pup.tsv`. Required. |
| `--pup-sha256` | `SHA256` | Use the source PUP's SHA-256 from `pup.tsv`. Required. |
| `--output-dir` | `DIR` | Write the two hypercall site tables to this directory. Default `docs/lv1`. |

#### `cellgov dev repository-census`

Boot one LV2 kernel from its entry and emit its repository reads.

```console
$ cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192
$ cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../repository-census --max-steps 200000
```

```
Usage: cellgov dev repository-census [OPTIONS] --fw <VERSION> --pup-sha256 <SHA256> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted kernel ELF, or a SELF the configured vault can open. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--fw` | `VERSION` | Select the firmware version from `pup.tsv`. Required. |
| `--pup-sha256` | `SHA256` | Use the source PUP's SHA-256 from `pup.tsv`. Required. |
| `--output-dir` | `DIR` | Write the repository read table to this directory. Default `docs/lv1`. |
| `--max-steps` | `N` | Stop the boot after this many runtime steps. Default `1000000`. |

#### `cellgov dev rpcs3-attribute`

Answer which HLE call wrote a guest address, from a trace.

```console
$ cellgov dev rpcs3-attribute --trace hle.trace --addr 0x10000000 --len 0x40
$ cellgov dev rpcs3-attribute --trace hle.trace --ranked
```

```
Usage: cellgov dev rpcs3-attribute [OPTIONS] --trace <PATH> <--addr <HEX>|--list|--ranked|--name <SUBSTR>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--trace` | `PATH` | The HLE trace to read. Required. |
| `--addr` | `HEX` | Report the calls that wrote this guest address. |
| `--len` | `HEX` | Bytes covered from `--addr`, hex like the address (default 1). |
| `--list` | -- | List every call in the trace. |
| `--ranked` | -- | Rank the calls by how much they wrote. |
| `--name` | `SUBSTR` | Report only calls whose name contains this substring. |

#### `cellgov dev fixture-gen`

Regenerate a title's cross-runner fixture directory.

```console
$ cellgov dev fixture-gen --manifest title_manifests/NPUA80001.toml --cellgov cellgov.json --rpcs3 rpcs3.json --fw 4.93 --game-ver base
```

```
Usage: cellgov dev fixture-gen [OPTIONS] --manifest <PATH> --cellgov <PATH> --rpcs3 <PATH>
```

| Option | Value | Description |
| --- | --- | --- |
| `--manifest` | `PATH` | The title manifest the fixture is generated for. Required. |
| `--cellgov` | `PATH` | CellGov's observation JSON. Required. |
| `--rpcs3` | `PATH` | The other runner's observation JSON. Required. |
| `--fixtures-dir` | `DIR` | Fixture tree the cell's directory is created under. |
| `--allow-divergence` | -- | Write the fixture even when the two observations disagree. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |

#### `cellgov dev titles-gen`

Regenerate the title documents from the registry and fixtures.

```console
$ cellgov dev titles-gen
```

```
Usage: cellgov dev titles-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--registry` | `DIR` | Title registry directory. |
| `--fixtures-dir` | `DIR` | Cross-runner fixture directory. |
| `--output-dir` | `DIR` | Directory the generated documents are written under. |

#### `cellgov dev cli-gen`

Regenerate `docs/cli.md` from this command tree.

```console
$ cellgov dev cli-gen
```

```
Usage: cellgov dev cli-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `PATH` | Document to write. |

#### `cellgov dev workspace-gen`

Regenerate Cargo-derived regions of `docs/architecture/workspace.md`.

```console
$ cellgov dev workspace-gen
```

```
Usage: cellgov dev workspace-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `PATH` | Architecture document to update. |

#### `cellgov dev relations-gen`

Regenerate the SPU sequence-relation catalog from its rows.

```console
$ cellgov dev relations-gen
```

```
Usage: cellgov dev relations-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output-dir` | `DIR` | Directory that receives the catalog's Markdown and JSON files. |

#### `cellgov dev relations-check`

Check a fused form's result states against the relation catalog.

```console
$ cellgov dev relations-check fused_results.json
```

```
Usage: cellgov dev relations-check [OPTIONS] <FILE>
```

| Argument | Description |
| --- | --- |
| `FILE` | The result-state file. Required. |

```
Input:
  FILE holds result states. Each entry names a catalog row, a register
  assignment, a start state, and the state a fused form leaves from it;
  docs/reference/spu_sequence_relations.md gives the form. The command
  runs the row's sequence A from each start state and compares the
  complete observed state. It runs nothing from the file. A result state
  that differs gives status 4.
```

#### `cellgov dev completions`

Print a shell completion script for this command tree.

```console
$ cellgov dev completions bash
$ cellgov dev completions pwsh
```

```
Usage: cellgov dev completions [OPTIONS] <SHELL>
```

| Argument | Description |
| --- | --- |
| `SHELL` | Shell the script is written for. One of `bash`, `zsh`, `pwsh`. Required. |

```
The script goes to stdout; redirect it to where the shell reads it:

  bash  cellgov dev completions bash > ~/.local/share/bash-completion/completions/cellgov
  zsh   cellgov dev completions zsh > "${fpath[1]}/_cellgov"
  pwsh  cellgov dev completions pwsh >> $PROFILE

Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

#### `cellgov dev gen-manifest`

Emit a title-manifest stub from an install record.

```console
$ cellgov dev gen-manifest --title-id NPUA80001
$ cellgov dev gen-manifest --firmware 4.93
$ cellgov dev gen-manifest --record vfs/.cellgov/installs/titles/NPUA80001/base.install.toml --force
```

```
Usage: cellgov dev gen-manifest [OPTIONS] <--record <PATH>|--title-id <ID>|--firmware <VERSION>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--record` | `PATH` | An install record to read directly. |
| `--title-id` | `ID` | A title id whose base record is looked up under `--installs`. |
| `--firmware` | `VERSION` | A firmware version whose record is looked up under `--installs`. |
| `--installs` | `DIR` | Install-records directory `--title-id` and `--firmware` are resolved under. |
| `--registry` | `DIR` | Registry directory the stub is written into. |
| `--force` | -- | Overwrite an existing manifest. |

```
Notes:
  A title's base record generates that title's manifest; a title-update
  record is refused by name. The stub's system_ver is read from the
  installed tree's PARAM.SFO. That tree, and the record directory
  --title-id and --firmware default to, sit under the store root
  --vfs-root names, so the tree must be present there. A firmware
  record generates the manifest for the system software the firmware
  ships. That manifest names no firmware version: the store holds the
  version, and the manifest resolves against whichever firmware --fw
  selects.
```

#### `cellgov dev record-anchors`

Re-measure titles and rewrite their committed anchors.

```console
$ cellgov dev record-anchors --title flow
$ cellgov dev record-anchors --all --fw 4.93
```

```
Usage: cellgov dev record-anchors [OPTIONS] <--all|--title <NAME>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Re-measure every title in the registry. |
| `--title` | `NAME` | Re-measure one title by short name. |
| `--fw` | `VERSION` | Record only the declared cells at this firmware version. |
| `--game-ver` | `base\|VERSION` | Record only the declared cells at this game version. |
| `--registry` | `DIR` | Registry directory; must be the one the measurement reads. |

#### `cellgov dev oracle-gap`

Build the local oracle-gap overlay from the operator checkout.

```console
$ cellgov dev oracle-gap
```

```
Usage: cellgov dev oracle-gap [OPTIONS]
```

#### `cellgov dev ppu-trace-replay`

Replay an RPCS3 PPU instruction trace and report each decoded kind.

```console
$ cellgov dev ppu-trace-replay target/ppu_trace.bin --references crates/cellgov_fuzz/tests/fixtures/ppu_reference
$ cellgov dev ppu-trace-replay target/ppu_trace.bin --skip-context-dependent --format json
```

```
Usage: cellgov dev ppu-trace-replay [OPTIONS] <TRACE>
```

| Argument | Description |
| --- | --- |
| `TRACE` | The trace the patched RPCS3 wrote. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--references` | `DIR` | Directory of PPU reference files whose console vectors decide a failure. |
| `--skip-context-dependent` | -- | Count the reservation and time-base records as skipped. |
| `--max-failures` | `N` | Most failures to list; the counts cover every record. Default `20`. |

```
Failure classes:
  undefined          the documents leave every differing bit undefined
  cellgov-defect     a console vector with the record's inputs agrees with RPCS3
  rpcs3-divergence   a console vector with the record's inputs agrees with CellGov
  context-dependent  the outcome depends on state one replayed instruction lacks
  unclassified       no other class fits

Exit codes particular to this command:
  1   a failure is a cellgov-defect or unclassified; also the shared
      failed-operation status when TRACE or --references could not be
      read or parsed
  10  no failure needs triage and no record was replayed: the trace
      holds none, or --skip-context-dependent skipped every one
  141 stdout was closed by a downstream reader
```

#### `cellgov dev fuzz`

Run a typed interpreter or decoder campaign.

```
Usage: cellgov dev fuzz [OPTIONS] <COMMAND>
```

##### `cellgov dev fuzz ppu-instruction`

Check generated PPU instructions.

```console
$ cellgov dev fuzz ppu-instruction --seed 7 --count 1000
$ cellgov dev fuzz ppu-instruction --quiet --progress --count 100
$ cellgov dev fuzz ppu-instruction --seed 7 --count 1000 --reduction on-finding
```

```
Usage: cellgov dev fuzz ppu-instruction [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--campaign-version` | `CAMPAIGN_VERSION` | Serialized generator version required for exact replay. Default `4`. |
| `--seed` | `SEED` | Master deterministic seed. Default `1`. |
| `--first` | `FIRST` | First case index in a bounded range. Default `0`. |
| `--count` | `COUNT` | Number of case indices to consider. Default `100`. |
| `--replay-case` | `REPLAY_CASE` | Run exactly this original case index. |
| `--shard` | `SHARD` | Zero-based deterministic shard index. Default `0`. |
| `--shards` | `SHARDS` | Number of deterministic shards. Default `1`. |
| `--workers` | `WORKERS` | Host worker count; defaults to available parallelism. |
| `--cancel-after` | `CANCEL_AFTER` | Stop at this deterministic offset in the requested range. |
| `--deadline-ms` | `DEADLINE_MS` | Host deadline in milliseconds. The engine checks it between bounded batches. |
| `--progress` | -- | Show a progress bar on stderr; threshold lines when stderr is not a terminal. |
| `--finding-limit` | `FINDING_LIMIT` | Maximum detailed findings to retain. Default `20`. |
| `--sequence-words` | `SEQUENCE_WORDS` | Number of words generated for each sequence case. |
| `--strategy` | `STRATEGY` | Generate typed instruction forms or raw decoder words. One of `structured`, `raw-words`. Default `structured`. |
| `--check` | `CHECK` | Select checks from the chosen engine. One of `all`, `invariant`, `metamorphic`, `paths`. Default `all`. |
| `--reference` | `PATH` | Optional versioned independent PPU or SPU reference artifact. |
| `--reduction` | `REDUCTION` | Request reduction of retained findings. One of `none`, `on-finding`. Default `none`. |
| `--reduction-policy` | `REDUCTION_POLICY` | Candidate selection policy for reduction. One of `deterministic`, `greedy`. Default `deterministic`. |
| `--reduction-budget` | `REDUCTION_BUDGET` | Maximum candidate evaluations spent on each finding. Default `4096`. |
| `--artifacts-dir` | `DIR` | Directory that receives one versioned artifact per retained finding, and one counterexample fixture per sequence-relation finding. Default `target/fuzz-findings`. |

```
Exit codes particular to this command:
  0   every scheduled case ran, with or without findings; the summary
      line's outcome field says which, and each finding line names a
      replay
  1   the shared failed-operation status when --reference could not be
      read or disagreed with the interpreter, or a worker failed
  10  the range ended on --deadline-ms or --cancel-after before every
      case ran, findings or not
  11  every case ran and none was eligible for its check
  12  the engine failed inside the harness rather than the target
  13  a finding's artifact could not be stored; its evidence was printed
  14  a retained finding's reduction failed; its original case is stored
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz ppu-sequence`

Check generated PPU sequences.

```console
$ cellgov dev fuzz ppu-sequence --seed 7 --count 100 --sequence-words 16
```

```
Usage: cellgov dev fuzz ppu-sequence [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--campaign-version` | `CAMPAIGN_VERSION` | Serialized generator version required for exact replay. Default `4`. |
| `--seed` | `SEED` | Master deterministic seed. Default `1`. |
| `--first` | `FIRST` | First case index in a bounded range. Default `0`. |
| `--count` | `COUNT` | Number of case indices to consider. Default `100`. |
| `--replay-case` | `REPLAY_CASE` | Run exactly this original case index. |
| `--shard` | `SHARD` | Zero-based deterministic shard index. Default `0`. |
| `--shards` | `SHARDS` | Number of deterministic shards. Default `1`. |
| `--workers` | `WORKERS` | Host worker count; defaults to available parallelism. |
| `--cancel-after` | `CANCEL_AFTER` | Stop at this deterministic offset in the requested range. |
| `--deadline-ms` | `DEADLINE_MS` | Host deadline in milliseconds. The engine checks it between bounded batches. |
| `--progress` | -- | Show a progress bar on stderr; threshold lines when stderr is not a terminal. |
| `--finding-limit` | `FINDING_LIMIT` | Maximum detailed findings to retain. Default `20`. |
| `--sequence-words` | `SEQUENCE_WORDS` | Number of words generated for each sequence case. |
| `--strategy` | `STRATEGY` | Generate typed instruction forms or raw decoder words. One of `structured`, `raw-words`. Default `structured`. |
| `--check` | `CHECK` | Select checks from the chosen engine. One of `all`, `invariant`, `metamorphic`, `paths`. Default `all`. |
| `--reference` | `PATH` | Optional versioned independent PPU or SPU reference artifact. |
| `--reduction` | `REDUCTION` | Request reduction of retained findings. One of `none`, `on-finding`. Default `none`. |
| `--reduction-policy` | `REDUCTION_POLICY` | Candidate selection policy for reduction. One of `deterministic`, `greedy`. Default `deterministic`. |
| `--reduction-budget` | `REDUCTION_BUDGET` | Maximum candidate evaluations spent on each finding. Default `4096`. |
| `--artifacts-dir` | `DIR` | Directory that receives one versioned artifact per retained finding, and one counterexample fixture per sequence-relation finding. Default `target/fuzz-findings`. |

```
Exit codes particular to this command:
  0   every scheduled case ran, with or without findings; the summary
      line's outcome field says which, and each finding line names a
      replay
  1   the shared failed-operation status when --reference could not be
      read or disagreed with the interpreter, or a worker failed
  10  the range ended on --deadline-ms or --cancel-after before every
      case ran, findings or not
  11  every case ran and none was eligible for its check
  12  the engine failed inside the harness rather than the target
  13  a finding's artifact could not be stored; its evidence was printed
  14  a retained finding's reduction failed; its original case is stored
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz spu-instruction`

Check generated SPU instructions.

```console
$ cellgov dev fuzz spu-instruction --seed 7 --count 1000
```

```
Usage: cellgov dev fuzz spu-instruction [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--campaign-version` | `CAMPAIGN_VERSION` | Serialized generator version required for exact replay. Default `4`. |
| `--seed` | `SEED` | Master deterministic seed. Default `1`. |
| `--first` | `FIRST` | First case index in a bounded range. Default `0`. |
| `--count` | `COUNT` | Number of case indices to consider. Default `100`. |
| `--replay-case` | `REPLAY_CASE` | Run exactly this original case index. |
| `--shard` | `SHARD` | Zero-based deterministic shard index. Default `0`. |
| `--shards` | `SHARDS` | Number of deterministic shards. Default `1`. |
| `--workers` | `WORKERS` | Host worker count; defaults to available parallelism. |
| `--cancel-after` | `CANCEL_AFTER` | Stop at this deterministic offset in the requested range. |
| `--deadline-ms` | `DEADLINE_MS` | Host deadline in milliseconds. The engine checks it between bounded batches. |
| `--progress` | -- | Show a progress bar on stderr; threshold lines when stderr is not a terminal. |
| `--finding-limit` | `FINDING_LIMIT` | Maximum detailed findings to retain. Default `20`. |
| `--sequence-words` | `SEQUENCE_WORDS` | Number of words generated for each sequence case. |
| `--strategy` | `STRATEGY` | Generate typed instruction forms or raw decoder words. One of `structured`, `raw-words`. Default `structured`. |
| `--check` | `CHECK` | Select checks from the chosen engine. One of `all`, `invariant`, `metamorphic`, `paths`. Default `all`. |
| `--reference` | `PATH` | Optional versioned independent PPU or SPU reference artifact. |
| `--reduction` | `REDUCTION` | Request reduction of retained findings. One of `none`, `on-finding`. Default `none`. |
| `--reduction-policy` | `REDUCTION_POLICY` | Candidate selection policy for reduction. One of `deterministic`, `greedy`. Default `deterministic`. |
| `--reduction-budget` | `REDUCTION_BUDGET` | Maximum candidate evaluations spent on each finding. Default `4096`. |
| `--artifacts-dir` | `DIR` | Directory that receives one versioned artifact per retained finding, and one counterexample fixture per sequence-relation finding. Default `target/fuzz-findings`. |

```
Exit codes particular to this command:
  0   every scheduled case ran, with or without findings; the summary
      line's outcome field says which, and each finding line names a
      replay
  1   the shared failed-operation status when --reference could not be
      read or disagreed with the interpreter, or a worker failed
  10  the range ended on --deadline-ms or --cancel-after before every
      case ran, findings or not
  11  every case ran and none was eligible for its check
  12  the engine failed inside the harness rather than the target
  13  a finding's artifact could not be stored; its evidence was printed
  14  a retained finding's reduction failed; its original case is stored
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz spu-sequence`

Check generated SPU sequences.

```console
$ cellgov dev fuzz spu-sequence --seed 7 --count 100 --sequence-words 16
```

```
Usage: cellgov dev fuzz spu-sequence [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--campaign-version` | `CAMPAIGN_VERSION` | Serialized generator version required for exact replay. Default `4`. |
| `--seed` | `SEED` | Master deterministic seed. Default `1`. |
| `--first` | `FIRST` | First case index in a bounded range. Default `0`. |
| `--count` | `COUNT` | Number of case indices to consider. Default `100`. |
| `--replay-case` | `REPLAY_CASE` | Run exactly this original case index. |
| `--shard` | `SHARD` | Zero-based deterministic shard index. Default `0`. |
| `--shards` | `SHARDS` | Number of deterministic shards. Default `1`. |
| `--workers` | `WORKERS` | Host worker count; defaults to available parallelism. |
| `--cancel-after` | `CANCEL_AFTER` | Stop at this deterministic offset in the requested range. |
| `--deadline-ms` | `DEADLINE_MS` | Host deadline in milliseconds. The engine checks it between bounded batches. |
| `--progress` | -- | Show a progress bar on stderr; threshold lines when stderr is not a terminal. |
| `--finding-limit` | `FINDING_LIMIT` | Maximum detailed findings to retain. Default `20`. |
| `--sequence-words` | `SEQUENCE_WORDS` | Number of words generated for each sequence case. |
| `--strategy` | `STRATEGY` | Generate typed instruction forms or raw decoder words. One of `structured`, `raw-words`. Default `structured`. |
| `--check` | `CHECK` | Select checks from the chosen engine. One of `all`, `invariant`, `metamorphic`, `paths`. Default `all`. |
| `--reference` | `PATH` | Optional versioned independent PPU or SPU reference artifact. |
| `--reduction` | `REDUCTION` | Request reduction of retained findings. One of `none`, `on-finding`. Default `none`. |
| `--reduction-policy` | `REDUCTION_POLICY` | Candidate selection policy for reduction. One of `deterministic`, `greedy`. Default `deterministic`. |
| `--reduction-budget` | `REDUCTION_BUDGET` | Maximum candidate evaluations spent on each finding. Default `4096`. |
| `--artifacts-dir` | `DIR` | Directory that receives one versioned artifact per retained finding, and one counterexample fixture per sequence-relation finding. Default `target/fuzz-findings`. |

```
Exit codes particular to this command:
  0   every scheduled case ran, with or without findings; the summary
      line's outcome field says which, and each finding line names a
      replay
  1   the shared failed-operation status when --reference could not be
      read or disagreed with the interpreter, or a worker failed
  10  the range ended on --deadline-ms or --cancel-after before every
      case ran, findings or not
  11  every case ran and none was eligible for its check
  12  the engine failed inside the harness rather than the target
  13  a finding's artifact could not be stored; its evidence was printed
  14  a retained finding's reduction failed; its original case is stored
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz semantic`

Enumerate interpreter-owned semantic classes.

```console
$ cellgov dev fuzz semantic both
```

```
Usage: cellgov dev fuzz semantic [OPTIONS] [TARGET]
```

| Argument | Description |
| --- | --- |
| `TARGET` | Interpreter registry to enumerate. One of `both`, `ppu`, `spu`. Default `both`. |

| Option | Value | Description |
| --- | --- | --- |
| `--progress` | -- | Report a line after each selected interpreter. |

```
Exit codes particular to this command:
  1   a descriptor registry disagreed with its interpreter
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz raw`

Scan raw instruction words through one decoder.

```console
$ cellgov dev fuzz raw ppu --count 65536 --output ppu-bounded.json
$ cellgov dev fuzz raw spu --full --shard 0 --shards 16 --output spu-shard0.json
```

```
Usage: cellgov dev fuzz raw [OPTIONS] <--full|--count <COUNT>> <DECODER>
```

| Argument | Description |
| --- | --- |
| `DECODER` | Decoder whose outcomes to classify. One of `ppu`, `spu`. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--full` | -- | Scan one shard of the full 32-bit word space. |
| `--start` | `START` | First bounded word, in hexadecimal. |
| `--count` | `COUNT` | Bounded word count. |
| `--shard` | `SHARD` | Zero-based full-domain shard index. |
| `--shards` | `SHARDS` | Number of full-domain shards. |
| `--chunk-size` | `CHUNK_SIZE` | Maximum words per finite-domain batch. Default `65536`. |
| `--workers` | `WORKERS` | Host worker count; defaults to available parallelism. |
| `--cancel-after` | `CANCEL_AFTER` | Stop at this deterministic word offset. |
| `--deadline-ms` | `DEADLINE_MS` | Host deadline in milliseconds. The engine checks it between bounded batches. |
| `--progress` | -- | Report bounded progress after each batch. |
| `--finding-limit` | `FINDING_LIMIT` | Maximum detailed target panic records. Default `128`. |
| `--output` | `PATH` | Write the versioned JSON result here. |
| `--reduction` | `REDUCTION` | Request a same-class reduced case. One of `none`, `on-finding`. Default `none`. |

```
Exit codes particular to this command:
  1   the decoder panicked on at least one word; also the shared
      failed-operation status when --output could not be written or the
      sweep failed before its words were classified
  10  the scan ended on --deadline-ms or --cancel-after before every
      word ran, with no panic
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz census`

Classify every PPU word in a range against the decoder, the encoder and the gap tables.

```console
$ cellgov dev fuzz census --start 0x7c000000 --count 1048576 --output census-bounded.json
$ cellgov dev fuzz census --full --shard 0 --shards 16 --output census-shard0.json
```

```
Usage: cellgov dev fuzz census [OPTIONS] <--full|--count <COUNT>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--full` | -- | Cover one shard of the full 32-bit word space. |
| `--start` | `START` | First bounded word, in hexadecimal. |
| `--count` | `COUNT` | Bounded word count. |
| `--shard` | `SHARD` | Zero-based full-domain shard index. |
| `--shards` | `SHARDS` | Number of full-domain shards. |
| `--workers` | `WORKERS` | Host worker count; defaults to available parallelism. |
| `--progress` | -- | Report progress after each bounded batch. |
| `--output` | `PATH` | Write the versioned JSON result here. |

```
Exit codes particular to this command:
  1   a word broke a census property: a decoded word did not round-trip
      through the encoder, a rejection named a mnemonic outside the gap
      tables, a word under primary opcode 0 decoded, or the decoder
      panicked; also the shared failed-operation status when --output
      could not be written or a worker failed
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz census-merge`

Merge census shards that tile one word interval into one result.

```console
$ cellgov dev fuzz census-merge census-shard0.json census-shard1.json --output census.json
$ cellgov dev fuzz census-merge --full census-shard*.json --output census.json
```

```
Usage: cellgov dev fuzz census-merge [OPTIONS] <PATH>...
```

| Argument | Description |
| --- | --- |
| `PATH` | Versioned census results that tile one contiguous word interval. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--full` | -- | Refuse a merged interval that does not cover the whole 32-bit word space. |
| `--output` | `PATH` | Write the merged JSON result here. |

```
Exit codes particular to this command:
  1   the merged census holds a finding; also the shared failed-operation
      status when an input could not be read or parsed, carries a foreign
      schema version or inconsistent counts, the inputs do not tile one
      contiguous interval, --full found a shard missing at either end,
      or --output could not be written
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz replay`

Replay a versioned finding artifact against its original engine.

```console
$ cellgov dev fuzz replay --artifact target/fuzz-findings/finding.json
$ cellgov dev fuzz replay --artifact target/fuzz-findings/finding.json --reduced
```

```
Usage: cellgov dev fuzz replay [OPTIONS] --artifact <PATH>
```

| Option | Value | Description |
| --- | --- | --- |
| `--artifact` | `PATH` | Versioned finding JSON to replay. Required. |
| `--reduced` | -- | Replay the recorded reduced case instead of the original. |

```
Exit codes particular to this command:
  1   the stored finding reproduced; also the shared failed-operation
      status when --artifact could not be read or its independent
      reference no longer matched
  12  the engine failed inside the harness rather than the target
  15  the stored case no longer reproduces its finding
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz evaluate`

Run repeated trials of one engine at one budget and store their distributions.

```console
$ cellgov dev fuzz evaluate ppu-instruction --trials 30 --cases 1000 --output target/fuzz-evaluation/ppu-instruction.json
$ cellgov dev fuzz evaluate spu-sequence --trials 30 --cases 200 --sequence-words 16 --output candidate.json --baseline baseline.json
```

```
Usage: cellgov dev fuzz evaluate [OPTIONS] --output <PATH> <ENGINE>
```

| Argument | Description |
| --- | --- |
| `ENGINE` | Engine every trial runs. One of `ppu-instruction`, `ppu-sequence`, `spu-instruction`, `spu-sequence`. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--trials` | `TRIALS` | Number of trials; each runs one consecutive seed from --first-seed. Default `10`. |
| `--first-seed` | `FIRST_SEED` | Seed of the first trial. Default `1`. |
| `--cases` | `CASES` | Case indices every trial considers. Default `100`. |
| `--sequence-words` | `SEQUENCE_WORDS` | Number of words generated for each sequence case. |
| `--strategy` | `STRATEGY` | Generate typed instruction forms or raw decoder words. One of `structured`, `raw-words`. Default `structured`. |
| `--finding-limit` | `FINDING_LIMIT` | Maximum detailed findings each trial retains. Default `20`. |
| `--reduction` | `REDUCTION` | Reduce each trial's retained findings and record the cost. One of `none`, `on-finding`. Default `none`. |
| `--reduction-policy` | `REDUCTION_POLICY` | Candidate selection policy for reduction. One of `deterministic`, `greedy`. Default `deterministic`. |
| `--reduction-budget` | `REDUCTION_BUDGET` | Maximum candidate evaluations spent on each finding. Default `4096`. |
| `--workers` | `WORKERS` | Trials run at once; defaults to available parallelism. |
| `--progress` | -- | Report a line after each trial. |
| `--output` | `PATH` | Write the versioned JSON results here. Required. |
| `--baseline` | `PATH` | Stored evaluation to rank these results against. |

```
Exit codes particular to this command:
  1   the shared failed-operation status when --output could not be
      written or --baseline could not be read
  12  a trial's engine failed inside the harness; the results were
      still written
  16  the candidate regressed a validity or coverage metric against
      --baseline
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz compare`

Rank a stored evaluation against a baseline at equal budgets.

```console
$ cellgov dev fuzz compare --baseline baseline.json --candidate candidate.json
```

```
Usage: cellgov dev fuzz compare [OPTIONS] --baseline <PATH> --candidate <PATH>
```

| Option | Value | Description |
| --- | --- | --- |
| `--baseline` | `PATH` | Stored evaluation to rank the candidate against. Required. |
| `--candidate` | `PATH` | Stored evaluation under review. Required. |

```
Exit codes particular to this command:
  1   the shared failed-operation status when a stored evaluation could
      not be read or is not a complete evaluation
  16  the candidate regressed a validity or coverage metric against the
      baseline
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz smoke`

Run the bounded smoke set and hold every finding to a promoted regression.

```console
$ cellgov dev fuzz smoke --regressions crates/cellgov_fuzz/regressions
$ cellgov dev fuzz smoke --artifacts-dir target/fuzz-smoke/release --regressions crates/cellgov_fuzz/regressions
$ cellgov dev fuzz smoke --regressions crates/cellgov_fuzz/regressions --spu-references crates/cellgov_fuzz/tests/fixtures/spu_reference
```

```
Usage: cellgov dev fuzz smoke [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--artifacts-dir` | `DIR` | Directory that receives one minimized artifact per retained finding. Default `target/fuzz-smoke`. |
| `--regressions` | `DIR` | Regression directory whose open entries cover known findings. |
| `--spu-references` | `DIR` | SPU reference directory the set replays as its reference tier. |
| `--reduction-budget` | `REDUCTION_BUDGET` | Maximum candidate evaluations spent reducing each finding. Default `4096`. |
| `--progress` | -- | Report a line after each campaign. |

```
Exit codes particular to this command:
  1   a campaign retained a finding no promoted regression covers; its
      artifact names the exact replay. Also a reference file that does
      not match, a reference directory with a gap, and the shared
      failed-operation status when --regressions or --spu-references
      could not be read
  12  an engine failed inside the harness rather than the target
  13  a finding's artifact could not be stored; its evidence was printed
  14  a retained finding's reduction failed; its original case is stored
  17  a campaign or the reference tier reached less than its coverage
      floor, or its floor names a registry size that has changed
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz promote`

Promote a minimized finding artifact into a regression directory as open.

```console
$ cellgov dev fuzz promote --artifact target/fuzz-smoke/ppu-instruction-raw-words-3-0.json --regressions crates/cellgov_fuzz/regressions --name ppu-sthu-ra-zero --summary sthu-with-RA=0-trips-the-invalid-form-invariant --profile debug
```

```
Usage: cellgov dev fuzz promote [OPTIONS] --artifact <PATH> --regressions <DIR> --name <NAME> --summary <SUMMARY>
```

| Option | Value | Description |
| --- | --- | --- |
| `--artifact` | `PATH` | Minimized finding artifact to promote. Required. |
| `--regressions` | `DIR` | Regression directory that receives the artifact and the manifest entry. Required. |
| `--name` | `NAME` | Name of the regression: lowercase letters, digits, '-' and '_'. Required. |
| `--summary` | `SUMMARY` | What the finding is, in one sentence. Required. |
| `--profile` | `PROFILE` | Build profile the finding reproduces in. One of `both`, `debug`, `release`. Default `both`. |

```
Exit codes particular to this command:
  1   the artifact could not be read, the regression directory could not
      be loaded or written, the artifact is not minimized, or the finding
      or name is already promoted
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz spu-reference`

Replay every SPU reference file in a directory and name each SPU unit with no file.

```console
$ cellgov dev fuzz spu-reference crates/cellgov_fuzz/tests/fixtures/spu_reference
```

```
Usage: cellgov dev fuzz spu-reference [OPTIONS] <DIR>
```

| Argument | Description |
| --- | --- |
| `DIR` | Directory of reference files and their pending list. Required. |

```
Exit codes particular to this command:
  1   a file did not parse or replay, a vector differed from its expected
      end, or the directory's files and pending list do not give every
      SPU unit exactly one file or one pending entry; also the shared
      failed-operation status when DIR could not be read
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz ppu-reference`

Replay every PPU reference file in a directory and name each PPU unit with no file.

```console
$ cellgov dev fuzz ppu-reference crates/cellgov_fuzz/tests/fixtures/ppu_reference
```

```
Usage: cellgov dev fuzz ppu-reference [OPTIONS] <DIR>
```

| Argument | Description |
| --- | --- |
| `DIR` | Directory of reference files and their pending list. Required. |

```
Exit codes particular to this command:
  1   a file did not parse or replay, a vector differed from its expected
      end, or the directory's files and pending list do not give every
      PPU unit exactly one file or one pending entry; also the shared
      failed-operation status when DIR could not be read
  141 stdout was closed by a downstream reader
```

##### `cellgov dev fuzz spu-documented`

Generate the SPU floating-point vectors the documents define and replay them.

```console
$ cellgov dev fuzz spu-documented --output target/spu_documented.jsonl
```

```
Usage: cellgov dev fuzz spu-documented [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `PATH` | Write the list here as JSON lines, one vector per line. |

```
Exit codes particular to this command:
  1   CellGov differs from a component the documents fix, or a vector's
      instructions did not all run; also the shared failed-operation
      status when --output could not be written
  141 stdout was closed by a downstream reader
```

Generated by `cellgov dev cli-gen`. Do not hand-edit; rerun the
generator after changing a command, a flag, or an example.
