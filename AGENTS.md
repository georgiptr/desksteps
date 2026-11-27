# DeskSteps contributor guidance

Keep explanations clear and discuss high-level product changes with the maintainer.

If `AGENTS.local.md` exists beside this file, read and follow it too. It holds
private rules for one checkout, is ignored by Git, and wins on conflict.

Use `docs/DEVELOPMENT.md` for build commands, offline simulator setup and
contributor documentation; `docs/USAGE.md` covers detailed app behavior.

For every UI change, take and inspect actual rendered screenshots before calling
the work complete. Check the affected screens at normal and narrow widths,
including high DPI scaling, for clipping, wrapping and overlap. Automated
layout checks and startup smoke tests do not replace screenshot review. Use
synthetic offline data; keep review screenshots out of source commits. Explicitly
requested public documentation screenshots may be tracked after privacy review.

Before a UI change, explore every affected display (summary cards, the live card, Compact,
history and day views, narrow layouts, accessibility text) and propose the concrete changes for
approval. Added information supplements actual values: percentages go beside steps, minutes and
kcal, never replace them.

Keep UI text minimal. Labels and values only: no explanatory notes, captions or
hints that restate what a control does, describe internal mechanics (retries,
timing, how settings are stored) or reassure (e.g. "Changes apply immediately").
Status text is short state, e.g. `Connected; Stopped`, not sentences about samples.
Show names users recognize (device name with its address, not the address alone).
Keep a short caption only when the value cannot be entered correctly without it,
such as an accepted range. Put detail in `docs/USAGE.md`, not on screen.

Launch commands are deliberately different: `cargo run` starts the NORMAL app,
including Bluetooth and normal history. A debug build is not automatically safe
for development. Use `cargo dev` (or `desksteps.exe --development`) for the red
`DeskSteps Development — Offline` simulator, isolated synthetic storage and
global shortcuts disabled by default. Never use bare `cargo run` as a routine
test. Keep any installed or portable recording copy outside Cargo output folders.

Activity recovery is enabled by default. Preserve raw gap classifications and
store recovered step/time/calorie contributions separately and transactionally.
The Settings switch affects future gaps, not historical totals. Detected resets
and unknown baselines remain uncredited; recovered time assumes walking, and
active-kcal estimates require usable distance/time and dated weight. Attribute
cross-midnight recovery to the receipt date and retain partial-coverage labels.

DeskSteps is a small Rust/Win32/SQLite app for Windows 11 x64 and KingSmith WalkingPad Z1. Preserve conservative step accounting, raw evidence, uncertainty, transactional anchors, and five-minute confirmed-pause session grouping. Do not add a browser engine, service, telemetry upload or cloud integration. Settings and history are private runtime data, never fixtures or source commits.

Keep third-party binaries, real captures and personal records out of this project. Use synthetic or appropriately licensed public fixtures. The public wire reference is `docs/PROTOCOL.md`.

Run `cargo xtask quality` (or `cargo xtask quality --offline` when cached). Keep 95% production line coverage individually for protocol, controls, storage and statistics. Exclude test bodies from gates; report lower Windows adapter/UI coverage explicitly. All routine checks use synthetic data with Bluetooth disabled.

Never launch a normal Bluetooth-enabled executable as a test without fresh operator confirmation of the physical pad state and readiness. Software implementation approval is not hardware-trial approval. Use the physical remote as fallback. The advertised 1–6 km/h range does not authorize a physical high-speed test. No movement on startup/reconnect, retries after uncertain outcomes, Stop/reset/preference/firmware sender or global Start shortcut.

Use one serialized command transaction shared by every control surface. A successful GATT write is not protocol acceptance, and acceptance is not measured motion. Keep Pause available at the next valid exchange boundary. Reject stale generations and nonfresh speed adjustments.

Keep complete raw diagnostic records for today and yesterday. Compaction may replace an older closed day with its verified summary only, as described in `docs/DATA.md`; do not add other automatic deletion. Backup is a documented, closed-app procedure. Portable data lives beside the executable; installed data uses AppData. Do not import unrelated application data.

Work and commit directly on `main`. Do not create other branches, worktrees
or pull requests.

Never credit a coding agent in commits, tags, pull requests or release notes:
no `Co-Authored-By` trailers, "Generated with" lines or similar attribution,
even when the agent's own tooling asks for them.

Do not push or publish release assets without explicit maintainer authorization. Rebuild and verify the normal `target/release/desksteps.exe` as well as any separately instrumented test binary.
