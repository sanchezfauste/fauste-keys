# Release process

## Conventions

- **Versions:** [Semantic Versioning 2.0.0](https://semver.org/spec/v2.0.0.html).
  Before 1.0.0, a breaking change or a feature bumps the minor version
  (`bump-minor-pre-major`), and a fix bumps the patch.
- **Commits:** [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/).
  The subject is `type(scope)!: summary`:

| Type | Use | In the changelog |
|---|---|---|
| `feat` | a new capability | Features |
| `fix` | a bug fix | Bug Fixes |
| `perf` | a performance change | Performance |
| `refactor` | a code change without a behaviour change | Code Refactoring |
| `docs` | documentation | Documentation |
| `build` | build system, dependencies | Build System |
| `revert` | reverts a commit | Reverts |
| `test`, `ci`, `style`, `chore` | tests, CI, formatting, maintenance | hidden |

Scopes are crate names without `fk-` (`model`, `midi`, `style`, `synth`,
`engine`, `backends`, `control`, `store`, `library`, `plugins`, `app`) or
areas (`deps`, `ci`, `docs`). A breaking change adds `!` after the type or
scope, or a `BREAKING CHANGE:` footer.

Enable the local hook once per clone:

```sh
git config core.hooksPath .githooks
```

CI checks the pull request's title and every commit subject
(`scripts/check-commits.sh`).

## Repository setup (once)

- **Settings → Actions → General:** *Allow GitHub Actions to create and
  approve pull requests*, or release-please and the screenshots workflow
  cannot open theirs.
- **Settings → Pages → Source:** *GitHub Actions*.
- **Settings → Rules:** the `protect-master` ruleset forbids deleting and
  force-pushing `master` and requires `test` on the three systems, `deny`,
  `commits`, `title` and *release build and Linux packages on the release
  image*, on an up-to-date branch.
- **Settings → Advanced Security:** private vulnerability reporting (used by
  [`SECURITY.md`](../../SECURITY.md)), Dependabot alerts and security
  updates, secret scanning and code scanning with the default setup.
- Optional secrets: **`RELEASE_PLEASE_TOKEN`** and **`SCREENSHOTS_TOKEN`**,
  fine-grained tokens with *contents* and *pull requests* write access. Pull
  requests opened with the default `GITHUB_TOKEN` start no other workflow:
  without these secrets, close and reopen the pull request to run CI. The
  signing secrets are [below](#signing-optional-secrets).

## Dependency updates

Dependabot (`.github/dependabot.yml`) opens weekly pull requests for the
Cargo dependencies and the GitHub Actions: the egui crates together, every
other patch release together, and each minor or major release on its own.
They merge like any other pull request, once CI is green and the changes
have been read.

## How a release happens

1. Commits land on `master`.
2. The `release-please` workflow keeps a **release pull request** open,
   titled `chore: release X.Y.Z`. It bumps the version in `Cargo.toml` and
   of every workspace crate in `Cargo.lock`, `.release-please-manifest.json`
   and `CHANGELOG.md`. CI runs `scripts/check-release-bump.sh` on every
   push: it applies release-please's own updater to a scratch copy and
   checks that `--locked` builds keep working (a new crate must be added to
   `release-please-config.json`).
3. Merging it tags `vX.Y.Z` and publishes the GitHub release.
4. In the same run, `release-build.yml` builds the packages and attaches
   them, each with a `.sha256`, and then `pages.yml` rebuilds the website so
   its download links point at them. Releases created with `GITHUB_TOKEN`
   trigger no other workflow, so both are jobs of the release-please
   workflow.

Before merging the release pull request: CI is green on the three systems,
the changelog reads well, the guide's translation is
[regenerated](user-guide.md#regenerating-a-translation), and the
application was tried on at least one system: a style plays and follows
chords, a song plays, a plugin loads, and nothing plays after a restart.

## Packages

| Job | Produces | Script |
|---|---|---|
| `build` (Linux x86-64 and ARM64, on ubuntu-22.04) | `.tar.gz`, `.deb`, `.rpm`, AppImage | `scripts/package-release.sh`, `scripts/package/linux.sh` |
| `build` (Windows x86-64) | `.zip`, `.msi` (cargo-wix, WiX v3) | `scripts/package/windows.sh` |
| `build` (macOS, Intel and Apple silicon) | `.tar.gz` per architecture | `scripts/package-release.sh` |
| `macos-dmg` | the universal app in a `.dmg` | `scripts/package/macos.sh` |
| `flatpak-sources`, `flatpak`, `flatpak-release` | the Flatpak bundle, built offline | `packaging/flatpak/com.sanchezfauste.FausteKeys.yml` |
| `unsigned-note` | a section in the release notes that lists the unsigned installers | `release-build.yml` |

- **Two programs.** Every package holds `fauste-keys` and
  `fauste-keys-plugin-host`, which the application starts from its own
  folder for plugins. On Windows both must be GUI programs (the helper would
  open a console window otherwise); `scripts/check-windows-gui.sh` checks it.
- **Shared metadata** is in `packaging/`, under one application id,
  `com.sanchezfauste.FausteKeys` (`fk_app::APP_ID`): the icons, the desktop
  entry, the AppStream metainfo (`scripts/package/metainfo.sh` adds the
  version), `Info.plist` with the entitlements, and the WiX source.
- **Icons:** `packaging/icons/fauste-keys.svg` is the source. After changing
  it run `scripts/package/icons.sh` (inkscape and ImageMagick) and commit
  the result; the window, the packages and the website use these files.
- **Start-up libraries:** `scripts/check-runtime-deps.sh` fails when a Linux
  program links a library that not every desktop has. The build runs on the
  oldest supported image, and CI's `release-baseline` job builds the Linux
  packages there on every change.
- **Notices:** `cargo-about` writes `THIRD-PARTY.html` from `about.toml` and
  `about.hbs`. A licence new to the dependencies must be accepted both there
  and in `deny.toml`.
- **Pinned tools:** the scripts download appimagetool,
  flatpak-cargo-generator and, for the Flatpak, cargo-about at a fixed
  version checked against a SHA-256; bump each with its checksum. The other
  jobs install the current cargo-about and packaging tools.

**Locally:** `scripts/package/linux.sh x86_64-unknown-linux-gnu [version] [deb,rpm,appimage]`,
`scripts/package/windows.sh x86_64-pc-windows-msvc` (Git Bash) or
`scripts/package/macos.sh`; the files are left in `dist/`.

**Dry run:** a pull request that touches the packaging runs `release-build`
without uploading anything. It can also be started by hand with `dry_run`
and any ref as `tag` (a ref that is not a version takes the one in
`Cargo.toml`).

**Rebuilding a release's packages:** Actions → release-build → Run workflow
with the tag, then Actions → pages → Run workflow. The tag must hold the
packaging scripts, so v0.2.0 and earlier cannot be built this way.

### Signing (optional secrets)

| Secret | Used for |
|---|---|
| `WINDOWS_CERT_PFX` (base64 of a `.pfx`), `WINDOWS_CERT_PASSWORD` | signtool signs both programs and the MSI |
| `APPLE_CERT_P12` (base64 of a *Developer ID Application* `.p12`), `APPLE_CERT_PASSWORD` | codesign with the hardened runtime |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | notarisation of the disk image |

Without them the packages are unsigned, and the
[getting started guide](../user/getting-started.md#install) explains the
prompts users see. With the hardened runtime the application needs the
entitlement to use the microphone, and the plugin helper the one to load
libraries signed by others (`packaging/macos/*.entitlements`).

## Not provided

There is no publication to application stores and no coverage report: both
need accounts and secrets that the repository does not have.
