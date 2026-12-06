# Building Lili BIM: what has been measured

Measured on the sandbox this fork is developed in: **2 GB RAM, 1 vCPU**, Rust 1.100.1
(`$HOME/.cargo`), no swap (swapon needs root, which the sandbox does not give).

## The wall is `bimcraft-core`, not a dependency

`cargo check -p bimcraft-core -j1` was run to completion twice and both times the rustc
process compiling `bimcraft_core` was killed by the kernel (SIGKILL, out of memory):

| run | settings | peak rustc RSS | result |
|---|---|---|---|
| 2026-12-05 | dev profile, incremental on | 1773 MB | killed |
| 2026-12-06 | `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_DEV_PACKAGE_BIMCRAFT_CORE_OPT_LEVEL=0` | 1770 MB | killed |

Both runs had the box's 1993 MB fully used and a few MB free. `check` produces no code,
so this is the front end (parsing, type checking) of one 270k-line crate. `bimcraft-core`
does not depend on the `windows` crate, winit or any GUI crate, so the levers that help
programs whose wall is the `windows` crate (its opt-level, its codegen units, LTO) do not
move this number: there is no code generation yet when it dies.

A release build for `x86_64-pc-windows-gnu` is strictly heavier than `check`, so it cannot
be attempted before `check` fits.

## What would unblock a build here

Any one of:

1. **RAM.** 4 GB is the first size worth trying; 8 GB is comfortable. A 2 GB box with a
   swap file would also do it, but `swapon` needs root.
2. **Splitting `bimcraft-core`** into crates small enough to type-check separately. Hassan
   cancelled this on 2026-12-05 and it should not be restarted without him.
3. **GitHub Actions.** Disabled for the account: dispatch returns `422 Actions has been
   disabled for this user` (checked 2026-12-05; last successful run was 2026-12-04).
4. **Hassan's own machine**, with `build.cmd` from the repository root.

## Recipe for a box that can build (untested: no box has had the RAM)

```sh
rustup target add x86_64-pc-windows-gnu
# a mingw-w64 linker (e.g. llvm-mingw or mingw-w64-gcc) on PATH
cargo build --release --target x86_64-pc-windows-gnu -p bimcraft -p bimcraft-cli
# the MSI needs WiX on Windows: packaging/windows/bimcraft.wxs
```

## Persistence

`$HOME` survives between runs in this sandbox; `/downloads` does not. Keep the clone at
`$HOME/lili-bim` and set `CARGO_TARGET_DIR=$HOME/target` so a build resumes instead of
starting over.
