# JSON output

[Command reference](README.md)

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

`dev ref` writes a document with `format_version` 1. The `columns` array
gives the names in result order, even when two columns share a name.
Each array in `rows` has one value per column in that order. SQL NULL
becomes JSON null. Blobs use `0x` and lowercase hex digits. Infinite
numbers use the strings `inf` and `-inf`.

```json
{"format_version":1,"columns":["fw"],"rows":[["4.93"]]}
```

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

Generated by `cellgov dev cli-gen`. Do not hand-edit; rerun the
generator after changing a command, a flag, or an example.
