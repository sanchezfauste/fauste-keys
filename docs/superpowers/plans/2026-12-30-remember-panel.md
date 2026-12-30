# Remember the panel implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans.

**Goal:** The panel comes back, stopped, as it was left (R74).

**Architecture:** `fk-model` defines `Panel`; `fk-store` reads and writes
`panel.json`; the conductor captures the panel, publishes it with a
revision once it rests, and applies one at start; the session loads it and
the services thread saves it.

**Tech Stack:** Rust, serde, egui.

**Spec:** `docs/superpowers/specs/2026-12-30-remember-panel-design.md`

## Global Constraints

- `CLAUDE.md` rules. No new code on the audio callback.

## Review Focus

- Quitting before the restored style has loaded keeps the saved panel.
- The style's file is gone: notice, tempo and the rest return, path kept.
- A preview or the style editor never becomes the remembered style.
- A damaged or hand-edited `panel.json`.
- Nothing sounds after a restore, with the accompaniment on or off.

### Task 1: Model and store

**Files:** `crates/fk-model/src/{panel,config,lib}.rs`,
`crates/fk-store/src/{panel_io,paths,lib}.rs`; tests `panel.rs` in both.

**Produces:** `Panel` (`sanitize`), `PanelConfig { restore_at_start }`,
`load_panel(&Path, usize) -> (Option<Panel>, Vec<String>)`,
`save_panel(&Path, &Panel, usize) -> io::Result<()>`, `AppPaths::panel_file`.

- [x] Failing tests: round trip; missing file is `None`; damaged file set
  aside and backup used; a bad field takes its default and the others
  stay; values clamped.
- [x] Implement; tests pass.

### Task 2: Conductor

**Files:** `crates/fk-engine/src/{conductor,conductor/panel,snapshot}.rs`;
tests `crates/fk-engine/tests/it/panel.rs`.

**Produces:** `Command::RestorePanel(Option<Box<Panel>>)`,
`AppSnapshot::{panel: Arc<Panel>, panel_revision: u64}`.

- [x] Failing tests: everything returns and nothing plays; no revision
  without a change; one revision per rest; saved at `Shutdown`; each
  Review Focus line; the switch off.
- [x] Implement; tests pass.

### Task 3: Session, services, settings

**Files:** `crates/fk-app/src/{session,services}.rs`,
`crates/fk-app/src/ui/settings/arranger.rs`, both locales; tests in
`session.rs`, `ui_settings.rs`.

- [x] Failing tests: a second session has the first one's panel, silent;
  the checkbox changes the configuration.
- [x] Implement; tests pass.

### Task 4: Documentation and gate

- [x] Main spec (R28, R74, §5.3), user guide, technical docs, README.
- [x] fmt, clippy, whole suite, docs-sync and fresh code review.
