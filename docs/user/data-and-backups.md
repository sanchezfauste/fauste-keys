# Data and backups

## Where the app keeps its files

| System | Folder |
|---|---|
| Linux | `~/.local/share/fauste-keys` |
| Linux, Flatpak | `~/.var/app/com.sanchezfauste.FausteKeys/data/fauste-keys` |
| Windows | `%APPDATA%\fauste-keys\data` |
| macOS | `~/Library/Application Support/fauste-keys` |

The folder holds `config.json` (every setting), `soundmap.json` (the
sound substitutions), `favourites.json` (the favourite styles), `mixes.json` (each style's
and song's faders), `panel.json` (the panel as you left it) and
`registrations/` (one file per registration bank) and `setlists/` (one
file per setlist), each with a few
backups, `library.sqlite` (the library's index, rebuilt
if deleted), `window.ron` (the window's size and place), `Recordings/`
(your [recordings](recording.md)) and `logs/`
(the log, and a crash report if the interface ever fails). Setting the
environment variable `FAUSTE_KEYS_HOME` to another folder starts the app
with a separate state there.

## Backups

Everything is saved by itself. The settings, the sound substitutions, the favourites,
the mixes, the panel and each registration bank and setlist keep their previous versions next to
them, as `.bak1` (the newest), `.bak2` and so on. If one is damaged, the app sets it
aside with `.corrupt` in its name, opens the newest good copy and a notice says so.

To keep a copy of your own, or to take your set-up to another computer, close the app
and copy the whole folder. The styles, the songs and the sound libraries are not in it:
they stay in the folders where you have them.
