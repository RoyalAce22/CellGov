# `cellgov dev fuzz`

[Command reference](README.md) | [Exit codes](exit_codes.md) | [Global options](options.md)

Run a typed interpreter or decoder campaign.

```
Usage: cellgov dev fuzz [OPTIONS] <COMMAND>
```

## `cellgov dev fuzz ppu-instruction`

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

## `cellgov dev fuzz ppu-sequence`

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

## `cellgov dev fuzz spu-instruction`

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

## `cellgov dev fuzz spu-sequence`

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

## `cellgov dev fuzz semantic`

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

## `cellgov dev fuzz raw`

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

## `cellgov dev fuzz census`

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

## `cellgov dev fuzz census-merge`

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

## `cellgov dev fuzz replay`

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

## `cellgov dev fuzz evaluate`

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

## `cellgov dev fuzz compare`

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

## `cellgov dev fuzz smoke`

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

## `cellgov dev fuzz promote`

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

## `cellgov dev fuzz spu-reference`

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

## `cellgov dev fuzz ppu-reference`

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

## `cellgov dev fuzz spu-documented`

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
