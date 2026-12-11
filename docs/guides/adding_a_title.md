# Adding a title

A title is one TOML manifest under `title_manifests/`, named for its
content id. No Rust change is needed while the title fits the existing
checkpoint kinds (`process-exit`, `first-rsx-write`, `pc`) and the
standard PS3 VFS layout. The
[title harness](../architecture/title_harness.md) gives what a manifest,
a cell and an anchor are.

1. Install the title: `cellgov title install` (see
   [title](../cli/title.md)).
2. Write the manifest stub from the install record with
   `cellgov dev gen-manifest --title-id <ID>` (see
   [dev](../cli/dev.md)). It fills the generated fields and never
   overwrites an existing manifest. `title_manifests/manifest_template.README.md`
   describes each field; fill in the curated ones.
3. Boot the title with `cellgov boot run --title <name>`. To stop at a
   chosen retired instruction for an A/B measurement with the same step
   count, override the checkpoint for one run with
   `--checkpoint pc=0xADDR`.
4. Record the reference cell's anchor with
   `cellgov dev record-anchors --title <name>`, and commit the manifest
   with the anchor.
5. Regenerate the title pages with `cellgov dev titles-gen`.
