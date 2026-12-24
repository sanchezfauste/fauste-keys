# Library

`fk-library` keeps a cache of every style file and MIDI song under
`library.folders` in `library.sqlite` (`PRAGMA user_version` 2; an
index of layout 1 is rebuilt).
Losing it loses nothing: it is deleted and rebuilt when it does not open,
is not a database, or has another layout.

- **Tables.** `files` (path, root, first-level folder, name, size,
  modified time, parsed or not with the error, tempo, meter, the folded
  name and folder, and `kind`: 0 a style, 1 a MIDI song, with a song's
  title, bars, lyrics flag and folded title) and `songs` (the `FNRc`
  records of each style: title, genre, tempo, and the folded title,
  genre and keywords). One table for both kinds keeps the scan, the
  removal of rows and the favourites the same.
- **Scan.** Walks the roots (symbolic links not followed) for the style
  and song extensions (`STYLE_EXTENSIONS`, `SONG_EXTENSIONS`: `mid`,
  `midi`, `kar`; case-insensitive), each read up to its limit
  (`ScanLimits::from_config`: `limits.max_style_file_bytes`,
  `limits.max_smf_bytes`; a song is parsed with `parse_smf`,
  `Song::from_smf` and `Lyrics::from_smf`), and parses only files
  whose size or modified time changed, 500 per transaction, reporting
  progress every 100 entries, while walking too (`done` 0, so a search
  is answered and a cancel is seen during a long walk). Rows under a root
  no longer listed go; rows under a root that cannot be read, or one of
  whose folders cannot be read, stay (an unplugged disk keeps its
  styles; logged once per root). A file that cannot be read (as opposed
  to parsed) is not written and is tried again next scan. A cancelled
  scan removes nothing.
- **Search.** The query is folded (`fold`: lowercase, Latin accents to
  ASCII, other characters to one space) and split into words; every word
  must appear (`instr`, so `%`, `_` and quotes are plain text) in the
  name, the folder or a MIDI song's title, or else in one of a style's
  songs. Order: names starting with
  the first word, then names holding every word, then folder matches,
  then song matches (with the song shown), by name within each; at most
  `library.max_results`. An empty query lists by name. Filters: the kind
  (`Query::kind`: styles, songs, or both), one first-level folder, or a list of favourite paths; a favourite the index
  does not hold (file or folder gone) is listed after the others, failed,
  when its file name matches.
- **Thread.** `spawn_library` starts `fk-library`, which owns the index
  and takes `LibraryRequest`s (`Rescan`, `Search { seq, .. }`,
  `Shutdown`). Waiting requests are merged: the last search, the last
  rescan, and shutdown wins. Every 100 files a scan answers the newest
  search from the rows written so far, and a newer rescan or shutdown
  cancels it. The UI reads one `LibraryView` (`ArcSwap`): scan progress,
  counts, folders, the results and the `seq` they answer, and the last
  finished scan.
