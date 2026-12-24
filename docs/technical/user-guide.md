# The user guide, its translations and the website

The website is a landing page with a privacy policy ([`site/`](../../site))
and the user guide in [`docs/user`](../user/README.md), an
[mdBook](https://rust-lang.github.io/mdBook/), published on GitHub Pages
with their translations and with screenshots taken from the real interface
in each language. This page describes how.

| Path | Content |
|---|---|
| `docs/user/` | The English guide: the only source; `SUMMARY.md` is the book's table of contents |
| `site/` | The landing page and the privacy policy: templates, styles and scripts; `site/locales/<lang>.toml` holds their texts |
| `docs/i18n/<lang>/` | A translation, generated with AI, with `translation.toml` |
| `docs/images/` | The English screenshots: `main-screen.png` (README and guide) and `guide/*.png` |
| `docs/book.toml`, `docs/book-assets/` | The book's settings, the language menu and the AI notice |
| `crates/fk-app/tests/it/screenshots.rs` | The scripted scene the screenshots are taken from |
| `scripts/site/` | Taking and comparing screenshots, building and checking the site |
| `.github/workflows/pages.yml` | Builds and deploys the site |
| `.github/workflows/screenshots.yml` | Keeps `docs/images` up to date through a pull request |

## The site

`scripts/site/build.sh [<out-dir>]` (default `target/site`) builds:

- `/guide/`: the English book, and each translation under
  `/guide/<lang>/`;
- `/images/`: the screenshots (`docs/images`, or the ones taken for the
  build; see below);
- `/` and `/privacy.html`: the landing page and the privacy policy, and
  each translation under `/<lang>/`.

It refuses to replace a folder it did not build (outside the repository)
or anything in the repository but `target/…` and `_site`. mdBook is pinned
by `scripts/site/mdbook.sh`, which downloads the release for the host into
`target/tools/` on first use. `scripts/site/check-links.sh <site>` fails on
any `src` or relative `href` that does not resolve inside the site, and on
a missing `#anchor`.

`pages.yml` builds on pull requests that touch the landing page, its icon,
the guide, the interface, the locales or the site scripts (build, links and translations checked,
nothing deployed), and builds and deploys on pushes to `master` that touch
them and after each release's packages are attached. `ci.yml` also runs clippy with the `screenshots` feature on Linux, so
any change that stops the scene compiling fails its pull request. One-time setup: Settings → Pages → Source: GitHub Actions.
The site is served at <https://sanchezfauste.com/fauste-keys/>.

### The landing page

- **Texts:** `site/index.html` and `site/privacy.html` are templates;
  `scripts/site/landing.py` fills `{{ table.key }}` from
  `site/locales/<lang>.toml`. `en.toml` is the only source. Each translation
  records, in `[source-hash]`, the hash of the English texts it was made
  from (`python3 scripts/site/landing.py hash`).
- **The rule:** unlike the guide, these translations never lag behind: a
  pull request that changes `en.toml` updates every translation with it, and
  `check-translations.sh` fails otherwise. A new guide language needs its
  file in `site/locales`.
- **Downloads:** `build.sh` links each package of the latest release (from
  `gh release view`, or the file named by `FK_RELEASE_JSON`) by the pattern
  in `data-asset`. A row without packages is left out. A release that has
  none shows a note that points at building from source. The
  [release](release-process.md) rebuilds the site once its packages are
  attached.
- **The language** is shared with the guide (see "The visitor's language"
  below).

## The screenshots

The scene is an integration test of `fk-app`,
`crates/fk-app/tests/it/screenshots.rs`, built only with the `screenshots`
feature (which turns on `egui_kittest`'s wgpu renderer). It draws the real
interface on the fake controller the interface tests use, with a snapshot
the test writes: the Pop Ballad style playing Main B on a C major seventh,
three keyboard parts with sounds, a bank of registrations, a setlist, a
MIDI song with lyrics and a score, a library, the style editor with a
recorded section. It clicks its way to each screen with the labels of the
interface language (looked up in the locale, so the same scene runs in
every language), renders each frame off screen and writes PNGs. Every
value is fixed, so two runs give the same images; the scene needs no audio
device, MIDI port or display, but wgpu needs a GPU or a software Vulkan
driver (Mesa's lavapipe, `mesa-vulkan-drivers`, on CI).

- `scripts/site/screenshots.sh [--lang <locale>] [--out <dir>]` runs the
  scene (`FK_SHOTS_LANG`, `FK_SHOTS_OUT`) and reduces each image to an
  8-bit palette with ImageMagick when it is installed. The default output
  is `docs/images`, the committed English set.
- `scripts/site/localized-screenshots.sh <out-dir> [<lang>…]` takes the set
  of English and of each guide language into `<out-dir>/<lang>/`, mapping a
  guide language to the interface locale of `crates/fk-app/locales` that
  starts with its code (`es` to `es-ES`; a language with no locale keeps
  the English images).
- `build.sh` takes them through `FK_SHOTS_DIR`: the English ones replace
  `images/` in the site, the others go to `images/<lang>/`, and
  `guide.py images` points each translated page at its own copy, or leaves
  the English link when that screenshot is missing. `pages.yml` takes every
  language on `master` and only Spanish on a pull request, as a smoke test.
  The translated images are never committed.

Nobody retakes `docs/images` by hand, and a feature pull request never
carries them: `screenshots.yml` keeps `docs/images` in step with the
interface, after the merge. On a
push to `master` that touches `crates/fk-app/src/ui`, the locales, the
assets, the scene, the screenshot scripts or the workspace `Cargo.toml`
(the About window shows the version), and on `workflow_dispatch`,
it takes the English set and runs `scripts/site/compare-screenshots.sh`,
which compares each PNG with ImageMagick (`compare -metric AE -fuzz 5%`,
tolerating 50 pixels) and lists the images that changed, were added or
were removed. If any did, it force-pushes the branch
`docs/retake-screenshots` and opens or updates one pull request, "docs:
retake screenshots"; when nothing differs any more it closes that pull
request. The `shots` job builds and takes the images with read-only
permissions; the `publish` job, with write permissions, runs no build.
With the default `GITHUB_TOKEN`, the setting Settings → Actions → General →
"Allow GitHub Actions to create and approve pull requests" must be on, and
the pull request it opens starts no workflow (close and reopen it); a
repository secret `SCREENSHOTS_TOKEN` (a fine-grained token with contents
and pull requests write access) avoids both. Locally:
`scripts/site/screenshots.sh --out /tmp/new` and
`scripts/site/compare-screenshots.sh /tmp/new` list the differences;
`--apply` copies them into `docs/images`.

A new screenshot is a new `#[test]` in the scene that ends in
`save(&mut h, "guide/<name>.png")`, and a `![…](../images/guide/<name>.png)`
in the English page, with an alt text that says what the image shows.

## The guide in other languages

The English guide is the only source: pull requests change English only.
The translations are generated with AI and regenerated before each
release, never edited by hand in between. The one mechanical exception: a
pull request that moves, renames or deletes an image in `docs/images` also
updates the image links in `docs/i18n`, so the translated guides keep
building.

- **Languages:** the folders of `docs/i18n` (today `es`), the languages of
  the interface. `docs/i18n/<lang>/` mirrors `docs/user`: the same file
  names, the same `SUMMARY.md` entries (targets, order and nesting), the
  English heading ids (`{#id}` after each translated heading), and image
  links one level deeper (`../../images/…`).
- **Metadata:** `docs/i18n/<lang>/translation.toml` holds the language tag,
  its name in the language menu, the book title, the menu label,
  `source-commit` (the full hash of the `master` commit whose `docs/user`
  was translated) and `source-version` (its `git describe --tags --always`),
  and the notice text (`{version}` and `{commit}` placeholders) with the
  label of the link to the English page.
- **The notice:** every translated page says, in its language, that it was
  translated with AI from the English guide, may contain errors, names the
  version and commit, and links to the same page in English.
  `docs/book-assets/language-menu.js` adds it at the top of each page; the
  start page (`README.md`) also has it in its source, as
  `<div class="ai-notice" role="note">…</div>` linking to `../index.html`,
  so it shows without JavaScript.
- **The language menu:** the same script adds a globe button to the top
  bar of every book, English included. It links to the same page in each
  language, or to that language's start page when the page does not exist
  there yet.
- **The visitor's language:** an English page sends the visitor to the
  same page in their language. `docs/book-assets/site-language.js` decides:
  `?lang=en` stores English and stays; a stored choice (`localStorage`,
  `fauste-keys-guide-language`) wins; with nothing stored, the first tag of
  `navigator.languages` that is English (stay) or has a translation
  decides. Choosing a language in the menu, or the notice's link to
  English, stores the choice. Translated pages never redirect, and nothing
  moves without JavaScript. The decision is unit-tested with
  `node --test 'scripts/site/tests/*.test.js'`.
- **The build:** `scripts/site/guide.py build` copies `docs/` to a staging
  folder, writes `book-assets/languages.js` for each book, and runs mdBook
  with `src`, `language` and `title` overridden (`MDBOOK_BOOK__…`
  variables). `docs/book-assets/languages.js` in the source tree is an
  English-only stub, so a plain `mdbook serve docs` works (without the
  menu).
- **The check:** `scripts/site/check-translations.sh [<site>]` fails when a
  translation's files or `SUMMARY.md` entries differ from `docs/user` at
  its `source-commit` (not at `HEAD`, so English-only pull requests stay
  green), when the metadata is incomplete or `source-commit` is not an
  ancestor of `HEAD`, when the start page lacks the notice with the right
  version and commit, when a line ends in a hyphen (it renders with a
  space), or, given a built site, when a translated page is not marked
  with its language or lacks the menu and notice script. It needs the git
  history (`pages.yml` checks out with `fetch-depth: 0`). The script's
  unit tests: `python3 -m unittest discover -s scripts/site/tests -p 'test_*.py'`.

### Regenerating a translation

Do it on a `docs/…` branch from an up-to-date `master`, before merging the
release pull request, so the release ships a current guide in every
language.

1. List what changed: `python3 scripts/site/guide.py changed [<lang>…]`
   prints the English pages added, modified or deleted since each
   translation's `source-commit`.
2. Translate the changed pages with AI from `docs/user` at the branch's
   base commit (`git merge-base HEAD origin/master`):
   - keep code, keys, file paths, commands and links unchanged; image
     links become `../../images/…`;
   - use, for every interface label, the exact text of the app's locale
     file (`crates/fk-app/locales/<locale>/main.ftl`), so the guide
     matches the screen;
   - give every heading below the title the id of its English heading
     (`## Ajustes {#settings}`), so links to anchors stay unchanged;
   - copy new pages and `SUMMARY.md` entries, delete removed ones.
3. Set `source-commit` to that base commit and `source-version` to
   `git describe --tags --always <source-commit>`, and update the version
   and commit in the notice of `README.md`.
4. Build and check:
   `scripts/site/build.sh && scripts/site/check-links.sh target/site && scripts/site/check-translations.sh target/site`.
5. Commit as `docs(user): regenerate the <language> guide` and open the
   pull request.

A new language follows the interface: add its locale to
`crates/fk-app/locales` first, then a `docs/i18n/<lang>/` made the same
way.
