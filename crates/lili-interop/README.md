# lili-interop

The shared contract for the Lili app family, implemented once.

Every app in the family (LiliType, Lili PDF, Lili Document, Lili Markdown,
LiliBook, Lili Illustration, Lili Cad, Lili Building, Lili Lisp) depends on this
crate and adds a thin adapter. Lili Hub uses the same crate, so the rules cannot
drift between the launcher and the apps.

License: MIT OR Apache-2.0, like the craft bases.

## What it owns

| module | responsibility |
|--------|----------------|
| `argv` | `--open/--page/--export/--export-preset/--project/--handoff/--lang/--theme/--new-window/--quiet`; unknown flags are an error |
| `exit` | 0 ok, 2 bad args, 3 file missing, 4 unsupported, 5 license, 6 export failed, 7 target missing (Hub), 8 Hub missing |
| `handoff` | envelope read/verify: version, local paths only, sha256 |
| `project` | `.lili` read/write, unknown-field preservation, `outputs`/`chain` append, fixed `kind` set |
| `fonts` | `fonts.index.json`, `LILIFONTS`, embedding rights: unknown families are allowed, only an explicitly restricted one is refused; only newly embedded fonts are checked, and the face actually embedded wins |
| `license` | `check_key_for` — the one license check every app and the Hub calls; `in_grace` / `days_since_expiry` for the 7-day rule |
| `presets` | `print` / `email` / `web` and the rights each needs |
| `canonical`, `sig`, `hash`, `version` | canonical JSON, Ed25519 verification, sha256, dotted version compare |

## Use it

```toml
lili-interop = "0.1"
```

Until the crates.io release, pin the tag:

```toml
lili-interop = { git = "https://github.com/ibnmolok05-code/lili-interop", tag = "v0.1.4" }
```

```rust
use lili_interop::{parse_args, handoff::{Envelope, RunResult}, project::Project, fonts::FontIndex};

let args = parse_args(std::env::args().skip(1))?;
if let Some(path) = &args.handoff {
    let env = Envelope::read(path)?;
    if let Err(err) = env.verify() {      // refuses URLs, missing files, bad sha256
        // Answered envelopes leave a result, success or failure; an envelope
        // that is not ours (malformed, wrong version) leaves nothing at all.
        if let (Some(result), Some(out)) =
            (RunResult::for_handoff_error(&err, env.intent, "lili.apps.you", "lili.apps.hub"), env.result.as_deref())
        {
            let _ = result.write_atomic(std::path::Path::new(out));
        }
        std::process::exit(err.exit().code());
    }
    // open env.primary(), honour env.intent, then write RunResult to env.result
}
```

An app never launches another app. To hand a file to a sibling it calls the Hub:

```
LiliHub.exe handoff --to lilipdf --intent review --file <path> [--wait]
```

Recorded so they are decisions rather than surprises. The first two are limits of
the contract this crate declares in `CONTRACT_VERSION`; the fix for each is named, and none of
them is improvised in an app.

**1. `Envelope::read` does not check the version; `verify` does.** `read` parses,
`verify` refuses, so the rule "an envelope with an unsupported version leaves no
result file" held only if every caller verified first, and one app would eventually
forget. **0.1.5 fixes the shape of it:** `Envelope::open` parses and verifies in one
call and returns an `EnvelopeError` that keeps the parsed envelope, so
`EnvelopeError::answer(me)` writes the failure result when one is owed and writes
nothing when it is not. `read` is `#[deprecated]` and points at `open`, so the
compiler says it in every app without breaking a build. Apps still on 0.1.4 must
call `verify` first, always. The rename to `read_unverified` waits for 0.2.0.

**2. The envelope carries no signature.** Provenance is the version and the shape,
and nothing else. No app may claim in code, comments or logs that an envelope was
verified as coming from the Hub. A signature field plus a Hub key is a contract
change of its own, parked on purpose.

**3. `desktopTemplate` is `deb` and `rpm` only.** An AppImage shows `productName`
in the menu; see `docs/interop.md` §0.2.

## Tests and conformance

```
cargo test
```

`tests/conformance.rs` runs the crate against `conformance/*.json`. Those fixtures
are the reference for the non-Rust member (LiliType is a wrapped web app): its
adapter must produce the same answers for the same inputs. See
`conformance/README.md`.

The prose contract, including the handoff chains and the ship checklist, is
`docs/interop.md` in the Lili Hub repository.
