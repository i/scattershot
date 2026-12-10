# AGENTS.md

Guidance for agents working in this repository.

## The one rule that outranks the others

**Write code a human will maintain after you're gone.** Optimize for the next
person reading a diff, not for the speed of producing one. A change that works
but nobody wants to touch is a failed change.

## Readability

- **Idiomatic over clever.** Use the plain constructs of the language. If a
  reviewer has to reverse-engineer a one-liner, expand it.
- **Structure first.** Small modules with one clear responsibility. If a file
  needs a section header comment to be navigable, split it.
- **Name things precisely.** `badge_radius`, not `br` or `size2`. Names carry
  the explanation so comments don't have to.
- **One argument per line** in definitions and calls once the list wraps.
- **Delete dead code.** No commented-out blocks, no `_v2` alongside `_old`. Git
  history is the archive.

## Comments

Comment the _why_, never the _what_. The code already says what it does.

Do not write:

- Banner comments, ASCII dividers, or decorative headers.
- Restatements of a signature above the signature.
- `// Step 1:` / `// Step 2:` sequences inside a function. Extract functions.
- Marketing adjectives. Code is not "blazing-fast" or "robust" because a
  comment says so.
- Emoji in source, logs, or commit messages.

Doc comments on public APIs are welcome when they state contracts: units,
ranges, ownership, coordinate spaces, allocation behavior.

## No AI slop

These are rejected on sight:

- `// TODO`, `...`, or stub bodies presented as finished work.
- Error handling that swallows an error and continues in a broken state.
- Abstractions with one implementation and no second caller in sight.
- Renaming or reformatting code you were not asked to change.

## Tooling

Check the prerequisites for a workflow before running it. If a tool a check
needs is missing or misconfigured, stop the affected step and say what failed,
how to fix it, and what did not run. Never pass off a skipped or substituted
check as verification.

Optional, used by the maintainer and safe to skip:

- [kache](https://github.com/kunobi-ninja/kache) as the `rustc-wrapper`, to
  share build artifacts between checkouts.
- RTK for shell commands it can rewrite.

## Regressions

New features and bug fixes get regression tests. For a bug fix, the test
comes first and is watched failing against the broken code.

Reproduce the gesture, not the internals: an editor bug is tested by driving
the pointer and keys through `egui_kittest` (see `crates/app/src/editor/tests.rs`),
not by calling the private method that misbehaved. Name the test for the
behavior.

## Layout

```
crates/core    The document, geometry, mark layout, and the exported spec and prompt.
               No UI and no platform code.
crates/render  Rasterizes marks over a screenshot with tiny-skia and the bundled font.
               The editor draws text through the same sprites, so the export matches.
crates/app     The `scattershot` binary: CLI, egui editor, export, clipboard.
tools          Repository checks.
```

Coordinates in `core` and `render` are pixels of the screenshot, origin top
left. `crates/app/src/editor/view.rs` and `crates/app/src/crop/overlay.rs` map pixels to screen points for their respective UIs.

## Checks

`rust-toolchain.toml` pins the compiler, since `-D warnings` makes every new
release's lints part of the contract. Bumping it is a deliberate commit that
fixes what the new lints find.

```bash
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release --workspace
node tools/check-rust-blank-lines.mjs crates
```

Run tests in release: CI runs the same suite, and a debug build of the
workspace buys nothing locally.

Rust items take a blank line between them. `cargo fmt` cannot express this,
so the last command checks it.

**Judge a check by its exit code, never by what it printed.** Piping through
`head`, `tail` or `grep` replaces the exit status with the pipe's own;
redirect to a file and test `$?`.

## Commits

Follow the seven rules from <https://cbea.ms/git-commit/>: subject in the
imperative under 50 characters, capitalized, no trailing period, blank line,
body wrapped at 72 explaining what and why. An `area:` prefix is fine
(`editor: Keep handles grabbable when zoomed out`).
