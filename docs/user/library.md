# The style library

The library finds a style among thousands without opening file dialogs.
It indexes every style file in the folders you give it, and searches
their names, their folders and the titles of the songs each style
suits.

## Adding folders

Open the library with the **Style** button or the **L** key. The first
time, it offers **Add a folder…**. More folders can be added, and
removed, under **Settings › Library**, which also has **Rescan** and the
indexing state. Subfolders are included. The first index of a large
collection takes a few seconds; after that only new or changed files are
read again. A folder on a disk that is not plugged in keeps its styles in
the library until it is removed from the list.

The index (`library.sqlite`) is only a cache: deleting it loses nothing,
it is built again.

## Searching

Type in the search field: every word must appear in the style's name or
folder, or in one of its songs. Case and accents do not matter, so
"cafe" finds "Café". Styles whose name starts with the first word come
first, then the other names that hold every word, then styles found by
their folder, then the styles found by a song: the
**Song** column then shows the song's title and genre.

- **All / Favourites** shows every style or only your favourites. A
  favourite whose file is gone (or whose folder was removed) stays
  listed, greyed out.
- The **folder** list limits the search to one folder of the collection.
- The status line shows how many styles there are, the indexing progress,
  and how many files could not be read (greyed out; hover to see why).
- **Open file…** opens the file dialog, for a style outside the library.

## Keys

| Key | What it does |
|---|---|
| ↑ / ↓ | Move the selection (and leave the search field) |
| Enter | Load the selected style; a style found by a song loads at the song's tempo |
| Space | Preview the selected style, or stop the preview (outside the search field) |
| Ctrl+D (Cmd+D on macOS) | Mark or unmark the selected style as a favourite |
| Escape | Close the library (and stop a preview) |

A double click also loads a style, and the star in front of a row marks
it as a favourite. While the library is open, the other computer-keyboard
shortcuts wait.

## Preview

Preview plays the selected style over a held C major chord, so you can
hear it without touching the keyboard. A play mark shows which one plays.
Stopping the preview, or closing the library, puts back the style that
was loaded before, at its tempo and Main variation; loading a style keeps the new one. A preview is not
started while a style is already playing.

Favourites are kept in `favourites.json`.
