# Notes on squig.link databases

What the survey (`cargo run --release -p squig-repo --example survey -- CACHE_FOLDER`) found on 2026-12-22. It opens each
database, loads one model and the first target. The app follows these rules in `crates/squig-repo`.

**Result: 146 of 151 databases work.** 142 use CrinGraph or a fork, 4 use modernGraphTool.

## Databases that do not work

| Database | Reason | What the app does |
| --- | --- | --- |
| `graph.hangout.audio/iem/5128/`, `/iem/711/`, `/headphones/` | The server answers 403 to other apps | Says so and offers *Open website*. No workaround |
| `dhrme.squig.link/headphones/` | `data/phone_book.json` does not exist (404) | Says that the list of models is missing |
| `squig.link/lab/hana/` | The list of models names files that do not exist (404) | Opens the list. Each model says that its measurement is missing |

Three more databases work, but list targets they never uploaded: `ekaudio`, `enemyspider`, `isaiahse`. Choosing such
a target says that it is missing.

## Differences between databases

- **Where targets are.** Older versions of the website keep `{name} Target.txt` next to the measurements, newer ones in
  `targets/`. Most databases are of the older kind. Newer versions have `default_DF_name` or `preference_bounds_name` in
  their configuration, so the app looks in `targets/` first when it sees one of these, and otherwise next to the
  measurements first. If the file is not there, it tries the other place.
- **Lists sorted in place.** `ideru` writes `files: ["B", "A"].sort(...)`. The app reads the list and sorts it by name.
- **Computed values.** Some write `PHONE_BOOK = "phone_book.json?" + new Date().getTime()`. That is not a plain value, so
  the app uses the default location, which is the same file.
- **Samples.** 132 databases have one measurement per side, 8 have three, 5 have five, and 1 has six. Some configurations
  announce more samples than a model has. Missing ones are skipped. If there are none with a number, the file
  without a number is used.
- **One side only.** Many models have only a left or a right measurement.
- **Smoothing.** 11 databases set `scale_smoothing` to 0.2, which makes curves less smooth.
- **Phone books.** Some start with a byte order mark, and some have misspelt keys (`Sufix`, `suffixes`). Both are accepted
  or ignored without losing the model.
- **Missing pages.** Some servers answer with a web page instead of 404. A file that starts with `<` and has no
  measurement rows counts as missing.
- **Share links.** `share=` holds names separated by commas. Newer versions also write `share=b62_...`, a packed form of the
  same list. The app reads both and writes the plain form.

## modernGraphTool

- Measurements are in `PATH.PHONE_MEASUREMENT` and targets in `PATH.TARGET_MEASUREMENT`, always in their own folder.
- Its *Avg* normalisation (mean level from 300 to 3000 Hz) has no equivalent in the older website. The app uses 60 dB
  loudness instead, which only moves curves up or down together.
- Its preference bounds use another file format and are not shown.
