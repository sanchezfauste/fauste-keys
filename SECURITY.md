# Security policy

## Reporting a vulnerability

Please report vulnerabilities **privately** through GitHub's
[*Report a vulnerability*](https://github.com/sanchezfauste/fauste-keys/security/advisories/new)
form, not in a public issue. Include the version, the platform, and the
steps or file that trigger the problem. We aim to acknowledge reports within
a week.

Only the latest release is supported with fixes.

## Threat model

Fauste Keys is a local desktop application:

- It makes **no network connections** and sends no telemetry.
- It reads styles, MIDI files, SoundFonts, SFZ instruments and samples chosen
  by the user, and its own state files. All are treated as untrusted input:
  - the parsers are total and fuzzed;
  - file sizes are limited (`limits.*` in the configuration);
  - a malformed file degrades to "not available", never to a crash.
- **Plugins are code.** A CLAP or VST3 instrument runs with the user's
  permissions. Each one has its own process, so a crash does not take the
  application down, but that process is not a security sandbox: load only
  plugins you trust. Scanning a plugin folder loads the plugins in it.
- Apart from plugins nothing it reads is executed, and nothing is written
  outside the application's own folder, a private temporary folder (the memory
  shared with plugin processes) or a place the user chooses.
- `unsafe` code is forbidden in every crate except `fk-plugins`, which hosts
  the plugins. Dependencies are checked by `cargo deny` (advisories,
  licences, sources) in CI.
