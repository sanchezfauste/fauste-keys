# Sound Guide Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A written guide to finding and choosing better sound libraries,
and a "Where to find sounds" link to it in Settings › Sound.

**Architecture:**
- A new user page, `docs/user/sounds.md`.
- In `fk-app`, a hyperlink in the Sound tab. It points at the page in
  the repository at the app's own version tag. The app fetches nothing:
  the system browser opens the page.

**Tech Stack:** Markdown, egui.

**Spec:** `docs/superpowers/specs/2026-12-10-phase4-better-sound-design.md` §4.4

## Global Constraints

- **No product names:** the guide names no product, library, site or
  vendor (rule 2). It describes kinds of libraries and kinds of sites.
- **Locales:** every new UI string goes in `en-US` and `es-ES`.

## Rulings made in the plan

- **The link:**
  - The ruling: the link is
    `https://github.com/sanchezfauste/fauste-keys/blob/v<version>/docs/user/sounds.md`,
    with `<version>` taken from the build (`CARGO_PKG_VERSION`). The
    release tags are `v<version>` (release-please, `include-v-in-tag`).
  - Why: the spec says the page is the one at the app's version.
  - Cost if wrong: a build made before its version's tag exists opens a
    page that is not there yet. Every released build has its tag.

## Review Focus

1. **The link:** it opens in the system browser and never loads inside
   the app.
2. **The guide:**
   - It names no product, library or site.
   - Its licence advice is accurate:
     - share-alike libraries can be used to play, including in public;
     - non-commercial libraries forbid paid use.

---

### Task 1: The link in Settings › Sound

**Files:**
- Modify:
  - `crates/fk-app/src/ui/settings/sound.rs`: a link above the
    libraries list.
  - `crates/fk-app/src/ui/about.rs`: add
    `pub fn sounds_guide_url() -> String`.
  - Both locale files: `settings-sounds-guide = Where to find sounds`.
- Test: `crates/fk-app/tests/it/ui_settings.rs`, test
  `sound_tab_links_the_sounds_guide`:
  - the Sound tab has a node labelled "Where to find sounds";
  - `about::sounds_guide_url()` ends with
    `/blob/v<CARGO_PKG_VERSION>/docs/user/sounds.md`.

- [ ] **Step 1:** Write the test. Run `cargo test -p fk-app --test it sound_tab`. Expected: FAIL.
- [ ] **Step 2:** Implement.
- [ ] **Step 3:** Run the same command. Expected: PASS.
- [ ] **Step 4:** Commit `feat(app): link the sound guide from the settings`.

### Task 2: The guide

- [ ] Write `docs/user/sounds.md` with these sections:
  - what a General MIDI SoundFont gives;
  - what SFZ instruments add;
  - what to look for:
    - velocity layers;
    - release samples;
    - round robins;
    - sample rate and size against memory and disk streaming;
  - licences:
    - permissive;
    - attribution;
    - share-alike;
    - non-commercial;
    - "free to use" with no licence;
  - where libraries are published, by kind of site;
  - adding a library and the sound map;
  - a suggested set-up.
- [ ] Link the guide from:
  - `docs/user/README.md`;
  - `docs/user/settings.md` (Sound);
  - `docs/user/getting-started.md` (adding a library).
- [ ] Add the spec's "As built (plan 4.4)" notes.
- [ ] Run the gate. Commit `docs: guide to finding sounds`.
