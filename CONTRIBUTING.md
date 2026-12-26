# Contributing to binaryen-next

Bug reports, fixes and more of Binaryen's C API are welcome.

## Before you start

- **Bugs**: open an issue with the code that builds the module, what you expected and what happened.
  A safe call that ends the process, or that reads or writes out of bounds, is a bug of this crate.
- **More of the C API**: open an issue first, with what you want to build with it. The crate wraps an
  instruction or an option when a compiler needs it.
- **A new dependency**: open an issue first, with why it is needed, its licence and its size.

## What you can change

| Welcome as a pull request | Open an issue first | Kept by the maintainers |
| --- | --- | --- |
| Bug fixes, tests, documentation | More of Binaryen's C API, a new dependency | Workflows, releases and versions, the licence |

What the maintainers keep still welcomes issues: report the problem, and one of us fixes it.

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
scripts/test-scripts.sh      # needs GNU awk
scripts/check-c-api.sh       # needs GNU awk and jq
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
  on its last commit, and every check of CI passing. The one exception is the update workflow, which
  pushes the commit that moves to a newer Binaryen, once the same checks have passed on it. GitHub
  refuses a commit without those checks, a force push and the deletion of `main` from everyone; it
  can't except one workflow from the approval, which is therefore a rule people follow.

## Moving to a newer Binaryen

`binaryen-sys-next` publishes a version `<N>.0.0` for each Binaryen release `version_<N>`, and a new
minor or patch version for a change of its own. The update workflow
(`.github/workflows/update.yml`) runs every day, and on demand from the Actions tab, and moves the
crate to each of them. The crate's major version is Binaryen's release too
([README.md](README.md#versions)):

1. **state** finds whether the version on `main` is released. If it isn't, nothing is updated:
   **resume** starts CI on `main` again to finish that release, and fails, so that a person hears of
   it. It leaves a run of CI still going there to finish. While crates.io has no version of the crate
   at all, the run ends here ([The first version](#the-first-version)).
2. **update** runs `scripts/update-binaryen.sh`, which sets the dependency to the latest
   `binaryen-sys-next`, and the crate to `<N>.0.0` for a newer Binaryen, or to its next minor version
   for a new version of `binaryen-sys-next` on the same one. It pushes the result, as the commit
   `BUILD: binaryen-sys-next <version>`, to the branch `update-binaryen`. When there is nothing
   newer, the run ends there.
3. **test** runs CI on that commit: the tests on Linux, Windows and macOS, and every other check,
   among them the C API check (below). Once they have passed, it writes them on the commit as
   statuses, which `main`'s rules require.
4. **release** fast-forwards `main` to the commit and deletes the branch.
5. **publish** starts CI on `main`, which publishes the version ([Releases](#releases)).

The new version holds everything merged into `main` since the last release, so what is merged is
ready to be released.

If a step up to **test** fails, `main`, the tags and crates.io stay as they were, the run is red, and
the next one tries again. When it keeps failing, the release needs a change of the crate. No issue is
opened: GitHub only notifies one person of a failed scheduled run, usually the last to have changed its
schedule.

Nobody reads Binaryen's changelog before an automatic release. A function that does something else under
the same declaration is only caught by the crate's tests, so each wrapped function needs one that runs
it.

### When an update fails

1. Read the CI run the **test** job names. Read
   [Binaryen's changelog](https://github.com/WebAssembly/binaryen/blob/main/CHANGELOG.md) for the C
   functions this crate calls.
2. Fetch the branch `update-binaryen`, commit the fix on it and push it. From then on, the workflow
   leaves the branch alone and its runs fail, which shows the update is in a person's hands.
3. Open a pull request from the branch. Merging it releases the version. Delete the branch then: the
   next update can't replace it while it holds your commits.

### When the C API changes

The compiler doesn't find every change of the C API: Binaryen's type handles are integers, so a
parameter that changes from one kind of handle to another (`BinaryenType` to `BinaryenHeapType`) still
compiles. `scripts/check-c-api.sh` compares the bindings of the crate's `binaryen-sys-next` with those
of the version before it, and fails on each function, type or constant `src/` uses that is gone or
changed, with its text before and after. For each one:

1. Read the change in `binaryen-c.h`, and in `binaryen-c.cpp` what the function does now
   ([Wrapping more of the C API](#wrapping-more-of-the-c-api)). Adapt the crate to it.
2. List the item in `scripts/c-api-changes.txt`, under `release <version of binaryen-sys-next>`, with
   what you checked. Replace the entries of an earlier version, which don't count any more.

When `scripts/changed-c-api-items.sh`, which finds the changes, has to read or leave out something
new, add the case to the bindings files of `scripts/tests/c-api` and, by hand, to its `expected.txt`:
`scripts/test-scripts.sh` checks them.

## Dependencies

The crate depends on `binaryen-sys-next` and `thiserror`, and its tests on `wasmtime` and
`serde_json`.

- **cargo-deny fails on an advisory**: update the affected crate (`cargo update --package <crate>`),
  or the dependency that pulls it in. An advisory with no fixed version is a decision for the
  maintainers, recorded in `deny.toml`'s `ignore` with the reason.
- **cargo-deny fails on a licence**: a dependency (or a new version of one) has a licence that isn't
  on `deny.toml`'s allow-list. The maintainers decide whether to accept it, or to use another
  dependency.
- **The outdated check fails** (`scripts/check-outdated.sh`), on any direct dependency but
  `binaryen-sys-next`, which the update workflow moves: raise the requirement in `Cargo.toml`
  to the latest release, run `cargo update`, and check the change like any other.

## Releases

The update workflow releases what `main` holds with each newer Binaryen. A maintainer releases it at
any other time with a pull request of its own, whose only commit, `CHORE: bump version to X.Y.Z`, sets
`version` in `Cargo.toml` and `Cargo.lock`, following
[semantic versioning](https://semver.org) over everything merged since the last release: a new feature
is a new minor version, a fix a patch version. The major version is Binaryen's release, so a breaking
change stays in its pull request until the next Binaryen, and joins it on the branch `update-binaryen`.

When `Cargo.toml` on `main` holds a version with no GitHub release, CI
(`.github/workflows/ci.yml`) runs every check, publishes the version on crates.io with
[trusted publishing](https://crates.io/docs/trusted-publishing) (no token is stored), then creates
the tag `v<version>` and the GitHub release. When one of these steps fails, the update workflow's next
run starts CI on `main` again, which does only what is left (crates.io can have taken the version
before the job failed). To start it by hand: `gh workflow run ci.yml --ref main`. Don't merge another
version before that one has its GitHub release: CI only looks at the version `Cargo.toml` holds.

CI makes the tags: never push one by hand. A `v*` tag can't be moved or deleted, and CI refuses to
release a version whose tag is on another commit, which leaves only a new version number.

### The first version

crates.io accepts a trusted publisher only for a crate that exists, so the first version is published
by hand, by an owner of the crate, from a clean checkout of `main` whose CI passed:

1. `cargo publish --locked`, with a crates.io token that may publish new crates; then revoke the
   token.
2. In the crate's settings on crates.io, add the trusted publisher: the repository
   `play-horizon/binaryen-next`, the workflow `ci.yml`, the environment `crates-io`. In the
   repository's settings on GitHub, create that environment, limited to the branch `main`.
3. `gh workflow run ci.yml --ref main`: CI finds the version on crates.io, and creates its release and
   tag, on the commit it was published from.

## Scheduled workflows

These run on `main`, and on demand from the Actions tab:

- **Update Binaryen** (`.github/workflows/update.yml`), every day: moves the crate to a newer Binaryen
  and releases it ([Moving to a newer Binaryen](#moving-to-a-newer-binaryen)).
- **Dependencies** (`.github/workflows/dependencies.yml`), every day: cargo-deny, which fails on a
  newly published advisory too, and the outdated check, which lists the direct dependencies that have
  a newer release in the job summary.
- **Keepalive** (`.github/workflows/keepalive.yml`), twice a month: enables the scheduled workflows
  again, since GitHub disables those of a public repository after 60 days without a commit.

## Licence

Unless you say otherwise, a contribution you submit for inclusion in the crate, as the Apache License
2.0 defines it, is licensed under both the [MIT licence](LICENSE-MIT) and the
[Apache License 2.0](LICENSE-APACHE), with no other terms.
