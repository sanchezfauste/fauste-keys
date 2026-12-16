# Sinking piano keys Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** A held key on the on-screen keyboard sinks like a real piano key, and stays highlighted in the accent colour.

**Architecture:** The geometry of a held key (its visible face, shortened at the front as the key tilts down; a black key also lowered) becomes a pure function in `crates/fk-app/src/ui/keyboard.rs`, tested from the app's integration tests. The painter uses it, keeps the key's own material colour blended with the accent, and adds the neighbours' shadows on its sides.

**Tech Stack:** Rust, egui.

**Spec:** `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §6.2 (the on-screen keyboard bullet), updated by this plan. Maintainer decisions (2026-12-16): the key must visibly sink as on a real piano, and keep a colour highlight.

## Global Constraints

- English in code, comments and docs; no brand names (CLAUDE.md rules 1–2).
- `unwrap`, `expect`, `panic` denied outside tests; prefer `get`.
- The UI never blocks.

## Review Focus

- A held key next to another held key: both sink, the shadows do not paint over a neighbour's face (the side shadow is drawn inside the held key's rectangle only).
- A held key inside the chord zone (tinted): the highlight still reads clearly against the tint.
- A very small board (60 points tall): the sink is still visible (at least 1 point) and the face never inverts (height stays positive).
- The middle C dot on a held C4 moves with the sunk face.

---

### Task 1: The sunk face and the new look

**Files:**
- Modify: `crates/fk-app/src/ui/keyboard.rs` (constants, a new `pub fn held_face`, the white- and black-key painting in `KeyboardView::show`)
- Test: `crates/fk-app/tests/it/ui_main.rs` (next to the existing `key_rect` tests)
- Modify: `docs/superpowers/specs/2026-12-08-fauste-keys-design.md` §6.2, `docs/user/` page describing the on-screen keyboard (find it with `grep -rln "on-screen keyboard" docs/user`)

**Interfaces:**
- Produces: `pub fn held_face(board: Rect, note: u8) -> Option<Rect>` — the visible face of `note` while held; `None` outside the 88 keys.

- [x] **Step 1: Write the failing tests** in `ui_main.rs`:

```rust
#[test]
fn a_held_white_key_shows_a_shorter_face() {
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    let up = keyboard::key_rect(board, 60).unwrap();
    let down = keyboard::held_face(board, 60).unwrap();
    assert_eq!(down.top(), up.top());
    assert_eq!((down.left(), down.right()), (up.left(), up.right()));
    assert!(up.bottom() - down.bottom() >= 2.0, "{up:?} {down:?}");
}

#[test]
fn a_held_black_key_drops_and_shortens() {
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(1040.0, 110.0));
    let up = keyboard::key_rect(board, 61).unwrap();
    let down = keyboard::held_face(board, 61).unwrap();
    assert!(down.top() > up.top());
    assert!(down.height() < up.height());
    assert!(down.height() > 0.0);
}

#[test]
fn the_sink_shows_on_the_smallest_board() {
    let board = Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 60.0));
    for note in [60, 61] {
        let up = keyboard::key_rect(board, note).unwrap();
        let down = keyboard::held_face(board, note).unwrap();
        assert!(up.bottom() - down.bottom() >= 1.0, "{note}");
        assert!(down.height() > 0.0, "{note}");
    }
    assert_eq!(keyboard::held_face(board, 20), None);
}
```

- [x] **Step 2: Run them and watch them fail**

Run: `cargo test -p fk-app --test it ui_main::a_held`
Expected: compile error, `held_face` not found.

- [x] **Step 3: Implement `held_face`.** White key: same rect with its bottom raised by `max(h * 0.035, 1.0)` (the front tilts away). Black key: top lowered by `max(h * 0.015, 0.5)` and bottom raised by `max(h * 0.04, 1.0)`. Name the fractions as constants (`WHITE_SINK`, `BLACK_DROP`, `BLACK_SINK`).

- [x] **Step 4: Run the tests and see them pass**

Run: `cargo test -p fk-app --test it ui_main::`
Expected: PASS.

- [x] **Step 5: Paint with it.** In `show`:
  - White held key: fill the full `key_rect` with the case-shadow colour first (the gap the key leaves at the front reads as depth), then the `held_face` with `tint(note, IVORY).lerp_to_gamma(theme::ACCENT, 0.6)`; no front lip; the fallboard shade deeper (as now); a side shadow on each edge inside the face (a horizontal gradient `from_black_alpha(70)` → transparent, `w * 0.12` wide) for the neighbours standing above it. Add a horizontal-gradient helper next to `gradient`.
  - Black held key: the cast shadow small (as now), the body drawn on `held_face`, colours `tint(note, EBONY).lerp_to_gamma(theme::ACCENT, 0.55)` for the body and the face from `..0.45` at the top to `..0.65` at the bottom, the front slope shorter (as now).
  - Middle C's dot sits on the face's bottom.
  - Update the module doc line ("held keys lit") to "held keys sink and light".

- [x] **Step 6: Look at it.** `cargo run -p fk-app` with `FAUSTE_KEYS_HOME` set to a scratch dir; turn on the computer keyboard and hold a chord inside and outside the chord zone. Check the Review Focus points by eye. Run `scripts/site/screenshots.sh` if the guide's screenshots show held keys (`grep -rn "keyboard" scripts/site/screenshots.sh`), otherwise skip.

- [x] **Step 7: Docs.** Spec §6.2: "a held key sinking (lit in the accent colour)" → "a held key sinking as on a piano: its front tilts away and its face shortens, the keys beside it shade its sides, and it keeps its ivory or ebony blended with the accent colour". The user guide's keyboard paragraph, one matching sentence; its Spanish page in `docs/i18n` is regenerated at release (per `docs/technical/user-guide.md`).

- [x] **Step 8: Verify and commit**

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace \
 && git add crates/fk-app docs && git commit -m "feat(app): held keys sink like a piano's and keep a colour highlight"
```

## Ledger

- Ruling: no black-key drop — the felt strip covers the top of every key, so a drop of a few points was never visible (review finding); a held black key shortens its front over a dark gap instead, as the white keys do — cost if wrong: a held black key reads a little less "sunk".
