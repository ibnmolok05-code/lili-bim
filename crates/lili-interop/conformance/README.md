# Conformance fixtures

Language-neutral cases every Lili app must satisfy. The Rust crate is tested
against them in `tests/conformance.rs`; a non-Rust adapter (LiliType) must pass
the same files with its own runner.

| file | what it pins down |
|------|-------------------|
| `argv.json` | argv parsing: values, `--flag=value`, unknown flags, missing values, bad page/preset |
| `exit-codes.json` | the numeric exit codes |
| `presets.json` | which embedding right each export preset needs |
| `fonts.json` | embedding decisions from a font index, including "check only newly embedded fonts" |
| `handoff.json` | envelope acceptance: URLs, missing files, sha256 mismatch, unknown version, unknown intent |
| `project.json` | `.lili` round-trip, unknown-field preservation, relative output paths, rejected versions |

Paths inside `handoff.json` are relative to this folder and are resolved by the
runner. `files/hello.pdf` is the fixture the hash cases use
(sha256 `49d4dd09…724018`).

Adding a case: add it to the JSON, make the Rust test pass, then make the adapter
pass. Never change an existing case to match an implementation.
