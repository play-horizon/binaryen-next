# Contributing to binaryen-next

Bug reports, fixes and more of Binaryen's C API are welcome.

## Before you start

- **Bugs**: open an issue with the code that builds the module, what you expected and what happened.
  A safe call that ends the process, or that reads or writes out of bounds, is a bug of this crate.
- **More of the C API**: open an issue first, with what you want to build with it. The crate wraps an
  instruction or an option when a compiler needs it.
- **A new dependency**: open an issue first, with why it is needed, its licence and its size.

## Setup

Requirements: [rustup](https://rustup.rs), which installs the toolchain `rust-toolchain.toml` names,
and what building Binaryen needs ([README.md](README.md#using-it)).

```sh
git clone https://github.com/play-horizon/binaryen-next.git
cd binaryen-next
cargo test
```

## Checks

Run these before opening a pull request; CI runs the same commands on every push to `main` and pull
request, the tests on Linux, Windows and macOS.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- --deny warnings
cargo test --locked
RUSTDOCFLAGS='-D warnings' cargo doc --locked --no-deps
cargo deny --locked check    # needs cargo-deny
```

Files use LF line endings.

## Wrapping more of the C API

- **No safe call may end the process or break Binaryen's memory.** Read what the C function does in
  Binaryen's source (`src/binaryen-c.cpp`, and what it calls), not only its comment in
  `binaryen-c.h`: an assertion, a `Fatal()`, an index it doesn't check. Make each impossible through
  the types, or check it first and return an `Error`. What validation catches needs no check, as
  long as building the expression is itself sound.
- Every `unsafe` block is minimal, and its `// SAFETY:` comment says why that call is sound.
- The global options go through the lock of `global_options`, for the time of the call that reads
  them.
- Every public item has a doc comment: what it does, its errors, its invariants, and an example where
  it helps.
- **Tests** run what they build in wasmtime, against results worked out by hand, and trigger every
  `Error` but `TypeRejected`, which no definition is known to cause. They are the modules of one test
  binary, `tests/main.rs`; `TooMany`, too large to cause through Binaryen, is tested beside `count`.

## Commits and pull requests

- Branch from `main`, and keep one focused change per commit and per pull request.
- Commit subjects are `TYPE: summary` under 50 characters, with one of `FEAT`, `FIX`, `DOCS`,
  `STYLE`, `REFACTOR`, `PERF`, `TEST`, `BUILD`, `CI`, `CHORE`. Add a body only when the change needs
  explaining.
- Documentation changes in the same commit as what it describes.
- Leave `version` in `Cargo.toml` as it is: maintainers choose it when they release.
- `main` changes only through a pull request: one approval by a maintainer other than its author, given
  on its last commit (a new push dismisses an earlier one), and every check of CI passing. Nobody
  pushes to it, no workflow does, and it is never force-pushed.

## Moving to a newer Binaryen

`binaryen-sys-next` publishes a version `<N>.0.0` for each Binaryen release `version_<N>`, and a new
minor or patch version for a change of its own. The outdated check
([Dependencies](#dependencies)) reports it here.

1. Set the version of `binaryen-sys-next` in `Cargo.toml`, then run
   `cargo update --package binaryen-sys-next`.
2. Read [Binaryen's changelog](https://github.com/WebAssembly/binaryen/blob/main/CHANGELOG.md) for
   the C functions this crate calls, and
   [`scripts/c-api-changes.txt`](https://github.com/play-horizon/binaryen-sys-next/blob/main/scripts/c-api-changes.txt)
   of `binaryen-sys-next`, the items of the C API that a release removed or changed. Adapt the crate
   to them. The compiler doesn't find them all: Binaryen's type handles are integers, so a parameter
   that changes from one kind of handle to another (`BinaryenType` to `BinaryenHeapType`) still
   compiles.
3. Run the checks: the tests run the crate's modules in wasmtime.

## Dependencies

The crate depends on `binaryen-sys-next` and `thiserror`, and its tests on `wasmtime` and
`serde_json`.

- **cargo-deny fails on an advisory**: update the affected crate (`cargo update --package <crate>`),
  or the dependency that pulls it in. An advisory with no fixed version is a decision for the
  maintainers, recorded in `deny.toml`'s `ignore` with the reason.
- **cargo-deny fails on a licence**: a dependency (or a new version of one) has a licence that isn't
  on `deny.toml`'s allow-list. The maintainers decide whether to accept it, or to use another
  dependency.
- **The outdated check fails** (`scripts/check-outdated.sh`): raise the requirement in `Cargo.toml`
  to the latest release, run `cargo update`, and check the change like any other.

## Releases

A maintainer releases what `main` holds with a pull request of its own, whose only commit,
`CHORE: bump version to X.Y.Z`, sets `version` in `Cargo.toml` and `Cargo.lock`, following
[semantic versioning](https://semver.org) over everything merged since the last release: below 1.0, a
breaking change, or a newer Binaryen, is a new minor version.

When `Cargo.toml` on `main` holds a version with no `v<version>` tag, CI
(`.github/workflows/ci.yml`) runs every check, publishes the version on crates.io with
[trusted publishing](https://crates.io/docs/trusted-publishing) (no token is stored) and creates the
GitHub release and its tag. When publishing fails, no tag is made: run all the jobs again, which look
again at what is left to do (crates.io can have taken the version before the job failed).

### The first version

crates.io accepts a trusted publisher only for a crate that exists, so the first version is published
by hand, by an owner of the crate, from a clean checkout of `main` whose CI passed:

1. `cargo publish --locked`, with a crates.io token that may publish new crates; then revoke the
   token.
2. In the crate's settings on crates.io, add the trusted publisher: the repository
   `play-horizon/binaryen-next`, the workflow `ci.yml`, the environment `crates-io`. In the
   repository's settings on GitHub, create that environment, limited to the branch `main`.
3. Run all the jobs of the last CI run of `main` again: it finds the version on crates.io, and creates
   its release and tag.

## Scheduled workflows

These run on `main`, and on demand from the Actions tab:

- **Dependencies** (`.github/workflows/dependencies.yml`), every day: cargo-deny, which fails on a
  newly published advisory too, and the outdated check, which lists the direct dependencies that have
  a newer release in the job summary.
- **Keepalive** (`.github/workflows/keepalive.yml`), twice a month: enables the scheduled workflows
  again, since GitHub disables those of a public repository after 60 days without a commit.

## Licence

Unless you say otherwise, a contribution you submit for inclusion in the crate, as the Apache License
2.0 defines it, is licensed under both the [MIT licence](LICENSE-MIT) and the
[Apache License 2.0](LICENSE-APACHE), with no other terms.
