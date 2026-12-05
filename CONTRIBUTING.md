# Contributing to ili9341

Thank you for your help. This file describes the setup of the repository. It also describes
what a change needs before a merge.

## Setup

1. Install Rust with [rustup](https://rustup.rs/). `Cargo.toml` declares the MSRV
   (`rust-version`). Add the embedded targets:
   `rustup target add thumbv6m-none-eabi thumbv7em-none-eabihf riscv32imc-unknown-none-elf`.
   For the Wokwi chip, also add `wasm32-unknown-unknown`.
2. Install [Task](https://taskfile.dev/installation/). All commands below use Task. Run
   `task` to list them.
3. Optional tools: if a task needs a tool that is missing, the task tells you.
   - [cargo-nextest](https://nexte.st/) for faster tests;
   - [cargo-deny](https://github.com/EmbarkStudios/cargo-deny) and
     [cargo-hack](https://github.com/taiki-e/cargo-hack);
   - [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) for coverage;
   - [typos](https://github.com/crate-ci/typos);
   - [mermaid-cli](https://github.com/mermaid-js/mermaid-cli) if you change diagrams. If
     Chromium cannot start its sandbox, set `MMDC_NO_SANDBOX=1`;
   - [uv](https://docs.astral.sh/uv/) for actionlint and zizmor (`task lint:actions`);
   - nightly Rust plus [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz) for fuzz tests;
   - [Kani](https://model-checking.github.io/kani/) for the proofs
     (`cargo install --locked kani-verifier && cargo kani setup`);
   - the `esp` toolchain from [espup](https://github.com/esp-rs/espup) for the Xtensa build;
   - [wokwi-cli](https://docs.wokwi.com/wokwi-ci/cli-installation) and a `WOKWI_CLI_TOKEN`
     for the simulation scenarios (`task wokwi:sim`).
4. Install the git hooks with [prek](https://prek.j178.dev/) (`prek install`), or with
   `pre-commit install`. Fast checks run on commit. On push, clippy and the tests run.

## Everyday commands

| Command | What it does |
|---|---|
| `task test` | Runs the tests (with nextest, if it is installed) and the doctests |
| `task test:prop` | Runs the property tests with 10000 cases |
| `task lint` | Runs clippy (pedantic), the separator ban, the README link check, typos, the mermaid check and the workflow lints |
| `task fmt` | Formats the code |
| `task doc` | Builds the docs with private items. It treats warnings as errors |
| `task build:embedded` | Builds the `no_std` crates for Cortex-M0+, Cortex-M4F and RISC-V |
| `task kani` | Runs the Kani proof harnesses |
| `task examples` | Lints and builds the Wokwi chip and the ESP32-C3 firmware |
| `task wokwi:sim` | Runs the Wokwi scenarios (needs `wokwi-cli` and a token) |
| `task fuzz:smoke` | Runs each fuzz target for a short time (needs nightly) |
| `task ci` | Runs all CI steps. Run it before you open a PR |
| `task clean` | Removes the build output. It keeps fuzz corpora and crash artifacts |

## Code style

- Every item has a doc comment. This includes private items.
- Do not use `mod.rs`. Use `foo.rs` plus `foo/`.
- Do not use `// ----` separator comments. Split the file into modules instead.
- Keep functions small. Extract helpers and give them descriptive names.
- `clippy::pedantic` and the safety-critical restriction lints must pass. If a lint is wrong
  in one place, put `#[expect(lint, reason = "...")]` on that item. The reason states the
  invariant that makes the code safe. Never use `#[allow]`.
- Do not use unsafe code. All crates forbid it.
- Do not use lossy `as` casts. Do not leave overflow to the build profile. Do not index
  without a bound check. On paths that a device or a bus can reach, do not panic. Return
  errors instead.
- `ili9341-commands` and `ili9341-ng` are `no_std` and do not allocate.
- The driver body is in `ili9341-ng/src/driver.rs`. One macro generates the blocking and
  the async driver from it. The interfaces in `ili9341-ng/src/interface.rs` work the same
  way.
- A change to the bus behavior of the driver also changes `ili9341-sim` where the model
  must follow. The same model runs in the Wokwi chip (`sim/wokwi-chip`).
- README and doc links use absolute URLs, because crates.io renders READMEs outside GitHub.
  Mermaid diagrams are welcome.
- Write docs and comments in [ASD-STE100 Simplified Technical English](https://www.asd-ste100.org)
  (STE): short sentences, active voice, no -ing forms, one idea per sentence.

The review rules for each area are in
[.github/instructions/](https://github.com/sunsided/ili9341/tree/main/.github/instructions).

## Branches

This repository uses **GitHub Flow**:

- `main` is always ready for a release.
- Do the work on `feature/<topic>` branches. Use feature branches for bug fixes too.
- Open a PR into `main`.
- An urgent fix of a release may use `hotfix/<topic>`.

Do not use other prefixes (`fix/`, `chore/`, `deps/`, ...). `task lint:branch`, the pre-push
hook and CI check the branch name. Besides `hotfix/*`, bot branches (`release/*` from
release-plz, `dependabot/*`) are the only exceptions. Rename Copilot's `copilot/*` branches to
`feature/*` before anyone works on them.

## Commits and pull requests

- Write commit subjects in the **imperative mood**, as Git itself does: "Add parser for pair
  lists", "Fix overflow in tile index". Do not write "Added ...", "Adds ..." or `feat: ...`.
  The first commits of this repository used Conventional Commits; that style is retired.
- Keep the subject to 72 characters or fewer. Start it with a capital letter. Do not end it
  with a period. Then add a blank line and a body that explains *why*. The `commit-msg` hook
  checks the subject.
- The subject verb does not set the version bump. release-plz finds API breaks with
  cargo-semver-checks; for a behavior change it cannot see, write a `Breaking:`
  line of its own (or `BREAKING CHANGE:`) in
  the body.
- A PR merges with a merge commit, or as a squash. A squash uses the PR title and
  description. Write both with care. GitHub deletes the head branch after the merge.
- Keep PRs focused. CI must be green.
- Write a changelog entry under `[Unreleased]` for every user-visible change; mark breaking
  ones `[**breaking**]`. Do not bump versions by hand: release-plz does that (see below).

## Releases

Versions follow [Semantic Versioning 2.0](https://semver.org/spec/v2.0.0.html), as Cargo
implements it. In `0.x`, a minor bump is a breaking change.

[release-plz](https://release-plz.dev/) does the releases. `ili9341-commands` and
`ili9341-ng` share one version. Each merge to `main` updates a release PR. On release,
release-plz turns the `[Unreleased]` heading of each changelog into the version. A merge of
that PR tags the main crate `ili9341-ng` as `vX.Y.Z` and `ili9341-commands` as
`ili9341-commands-vX.Y.Z`, and creates a GitHub Release for each tag. Each tag starts
`publish-crates-io.yml`. This workflow publishes the tagged crate to crates.io through
trusted publishing, in the protected `crates-io` environment (`vX.Y.Z` first publishes
`ili9341-commands` if it is not there yet). It also attaches the packaged crates, with build
provenance, to the GitHub Release, and the Wokwi chip (`chip.zip`) to the `vX.Y.Z` release.
`ili9341-sim` is never released.

If a publish fails, the tag stays. Fix the cause, then run the failed job again. Do not
delete and recreate the tag.

## License

If you contribute, you agree that your contributions are licensed under
`EUPL-1.2 OR MIT OR Apache-2.0`, the same terms as the project. See the License section of
the README.
