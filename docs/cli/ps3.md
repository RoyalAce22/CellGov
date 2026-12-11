# `cellgov ps3`

[Command reference](README.md) | [Exit codes](exit_codes.md) | [Global options](options.md)

Run a microtest on a retail PS3 and capture what it observes.

```
Usage: cellgov ps3 [OPTIONS] <COMMAND>
```

## `cellgov ps3 status`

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

## `cellgov ps3 deploy`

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

## `cellgov ps3 run`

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

## `cellgov ps3 fetch`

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

## `cellgov ps3 cleanup`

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

## `cellgov ps3 capture`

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

## `cellgov ps3 convert`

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

## `cellgov ps3 unlock`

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

## `cellgov ps3 peek`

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

Generated by `cellgov dev cli-gen`. Do not hand-edit; rerun the
generator after changing a command, a flag, or an example.
