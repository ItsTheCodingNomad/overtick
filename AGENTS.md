# overtick

`ARCHITECTURE.md` is the only design document. The code decides anything it does
not; no other file is a source of truth.

Reading costs more than writing: prefer deleting to adding, a type or name to a
sentence, one place for a fact to two, and short reports to long ones.

## Boundaries

- **One rule, one place**: every Screeps constant and rule lives once in
  `overtick-types`, `overtick-rules`, or `overtick-engine`. A second copy in a
  runtime, SDK, or test helper is a bug even when it agrees today.
- **Zero `unsafe` in core crates**: `overtick-types`, `overtick-rules`,
  `overtick-wire`, `overtick-pathfinder`, and `overtick-engine` forbid
  `unsafe_code`.
- **No panics in engine code**: `unwrap_used` and `expect_used` are denied in
  non-test code; handle invalid input via `ErrorCode` or explicit `Result`.
- **Determinism**: no wall-clock reads, no unseeded RNG, and no iteration over
  `HashMap`/`HashSet` whose order can leak into state, `Outbox`, or `EventLog`.
- **Dependency direction (`ARCHITECTURE.md` §1)**: keep `overtick-types`,
  `overtick-rules`, and `overtick-wire` lightweight and
  `wasm32-unknown-unknown`-clean.
- **Latest dependency versions**: when adding a crate in `Cargo.toml`, check
  `cargo info <crate>` and declare the latest release at its leftmost non-zero
  SemVer component (e.g. `1`, `0.23`, `0.4`).

## Writing prose

- Code says *what*; comments say only *why* (engine quirk, official parity
  reason, rejected alternative), 1–2 lines. Default: no comment.
- Paraphrase test: hide the code and read the comment; if it restates the code,
  delete it.
- Only `ARCHITECTURE.md`, `AGENTS.md`, `README.md`, and `CHANGELOG.md` live at
  root unless asked.
- What a bot or server owner has to change goes in `CHANGELOG.md` with the change.

## Verification & Gates

Run `./scripts/check.sh` before considering any change done. It enforces:
1. Nightly `rustfmt --check` matching `rustfmt.toml`.
2. `cargo clippy --workspace --all-targets -- -D warnings`.
3. `cargo clippy` on the `wasm32-unknown-unknown` crates (see the script).
4. `rustqual` complexity and duplication checks.
5. `scripts/api-check.sh`: a break in a published API needs a version bump.
6. `cargo test --workspace` (including `@screeps/engine` differential tests).

Every new engine mechanic must include a differential test against `oracle/`
matching official `@screeps/engine` behavior.

## Version control

Colocated **jj** + git: all mutations go through `jj` (always pass `--no-pager`
and `-m` in non-interactive shells); git is read-only.
