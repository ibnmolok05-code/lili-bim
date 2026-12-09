# The link to the shared kernel (lili-geom)

LiliBIM is one of the Lili apps that sweep profiles into solids, and every one of them uses the same
kernel. This repository takes it through one pinned revision and checks it with one test.

## The pinned revision

`Cargo.toml`, `[workspace.dependencies]`:

```toml
lili-geom = { git = "https://github.com/ibnmolok05-code/lili-geom", rev = "fde1459ab7703a85c67d237f392a9407dcc66a75" }
```

Pinned to a revision, never a branch, so the kernel cannot move under a build. LiliCad, Lili3D and
LiliBuilding pin the same one. `sketcore-record` is pinned the same way, at the revision lili-geom
itself pins.

`crates/kernel-pin` holds no product code: it carries the pin and one test, which builds a 100 x 60
mm rectangle through the kernel, extrudes it 25 mm and asserts the 150,000 mm3 the analytic volume
says. When LiliBIM starts using the kernel for real, that crate becomes the app's kernel module.

## Switching to a vendored copy or a submodule

One line. In `Cargo.toml`, `[workspace.dependencies]`, replace the `git = ...` entry above with:

```toml
lili-geom = { path = "vendor/lili-geom/crates/lili-geom" }
```

`vendor/lili-geom` is either a copy (a vendored kernel) or a git submodule; the line is the same
either way, and no crate changes, because each takes the kernel through `[workspace.dependencies]`.
Do the switch if the kernel goes private: a public repository cannot fetch a private one without a
token, and a token in a public repository is a leak.

## Running the test

```sh
cargo test -p bimcraft-kernel-pin
```
