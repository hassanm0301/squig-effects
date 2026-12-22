# Squig Effects: build specification

A Linux desktop app that browses squig.link measurement databases, shows the same graph as the website,
lets you build a parametric EQ on it, and applies that EQ to EasyEffects. Its interface follows EasyEffects 8.

This document is the source of truth. It is meant to be enough to build the whole project without further
design decisions. **[verified]** marks facts tested on 2026-12-22 with EasyEffects 8.3.3, Qt 6.12, Kirigami
6.33, cxx-qt 0.10 and the live sites.

## 1. Decisions

| Topic | Decision |
| --- | --- |
| Language | Rust for all logic. QML for screens. One small C++ file, only for the dark theme (section 7.2) |
| GUI | Qt 6 + Kirigami + kirigami-addons through `cxx-qt` 0.10, built with plain `cargo build` |
| Theme | Dark only, whatever the desktop uses. No theme setting |
| Layout | EasyEffects structure: header, graph on top, list on the left, editor on the right, bottom toolbar |
| Band editing | Vertical sliders with a gear popup, as in EasyEffects, plus draggable graph points |
| EasyEffects | Native package, 8.2.8 or later, running. 8.2.7 lacks per-channel band access |
| Other effects | Applying replaces the whole output chain, after a backup |
| Live preview | Optional toggle, off by default |
| Autoload | Optional checkbox when applying |
| Channels | One EQ for left and right |
| Language of the UI | English, every string wrapped in `qsTr()` |
| Library | One root folder, one folder per database, one subfolder per model |
| Scope | Website parity (section 6) |
| Distribution | Public source, users build it. No tagged release until the owner decides |
| Licence | GPL-3.0-or-later |

Out of scope: Flatpak EasyEffects, EasyEffects 7, input (microphone) effects, separate left/right EQ, light theme,
Windows/macOS, packages, telemetry, redistributing measurement data.

## 2. Squiglink repos

### 2.1 Site list

`https://squig.link/squigsites.json`: 125 entries, 151 databases. **[verified]**

```json
{ "username": "aden", "name": "aden", "urlType": "subdomain",
  "dbs": [ { "type": "IEMs", "folder": "/" }, { "type": "Headphones", "folder": "/headphones/" } ] }
```

| `urlType` | Base URL |
| --- | --- |
| `subdomain` | `https://{username}.squig.link` |
| `labFolder` | `https://squig.link/lab/{username}` |
| `root` | `https://squig.link` |
| `altDomain` | the entry's `altDomain` value |

Database URL = base + `folder`. Types seen: `IEMs`, `Headphones`, `Earbuds`, `5128`. The same username can appear in
several entries. A database's **ID** is its host and path in lower case, with the `.squig.link` or
`squig.link/lab/` part removed and every run of other characters turned into `-`. Examples:
`earphonesarchive-headphones`, `aden`, and `squig-link` for the root site. On a collision append `-2`.

### 2.2 Engines

| Engine | Detect | Phone book | Measurements | Targets |
| --- | --- | --- | --- | --- |
| CrinGraph and forks | page loads a `config*.js` that sets `DIR` | `PHONE_BOOK`, else `DIR + phone_book.json` | `DIR + "{file} {channel}{sample}.txt"` | `{name} Target.txt` in `DIR` or `DIR + "targets/"` |
| modernGraphTool | config contains `const CONFIG =` with `PATH` | `PATH.PHONE_BOOK` | `PATH.PHONE_MEASUREMENT + "/{file} {channel}.txt"` | `PATH.TARGET_MEASUREMENT + "/..."` |

- Targets: older versions of the site keep them in `DIR`, newer ones in `DIR + "targets/"`. Look in `targets/` first when the
  config has `default_DF_name` or `preference_bounds_name`, otherwise in `DIR` first, then in the other.
- Config file: the first script on the page whose name matches `config[^/]*\.js`. Paths resolve against the
  database URL. Strip query strings such as `?cachebust` when building the cache key only.
- Configs are JavaScript. Parse them with `oxc_parser` and read only literal values (strings, numbers, booleans,
  arrays, objects). Never evaluate them. A value that is not a literal counts as missing, except a list of names
  followed by `.sort(...)`, which is sorted by name.
- Values to read: `DIR`, `PHONE_BOOK`, `default_channels`, `num_samples`, `scale_smoothing`,
  `default_normalization`, `default_norm_db`, `default_norm_hz`, `max_channel_imbalance`, `default_y_scale`,
  `init_phones`, `targets`, `tiltableTargets`, `compTargets`, `default_DF_name`, `default_bass_shelf`, `default_tilt`,
  `default_ear`, `default_treble`, `preference_bounds_name`, `preference_bounds_dir`,
  `allowSquigDownload`, and for modernGraphTool `PATH`, `NORMALIZATION`, `VISUALIZATION`, `INITIAL_PHONES`,
  `INITIAL_TARGETS` and its target list.
- Defaults when missing: `data/`, `["L","R"]`, 1 sample, smoothing scale 1, dB normalisation at 60, 500 Hz,
  imbalance 5, 40 dB scale, no targets, no bounds.

Opening one model per database: 142 of 151 worked with CrinGraph rules and four with modernGraphTool's. The other five
and all oddities are explained in `docs/REPO_NOTES.md`. **[verified]**

### 2.3 Phone book

An array of brands `{ name, suffix?, phones: [...] }`. A phone is a string (its name and file) or an object:

- `name`; `file` (string or array, defaults to `name`); `collab`.
- With an array of files, variant labels come from `suffix` (array, joined to the name) or `prefix` (removed from the
  start of each file name). Otherwise the file name is the label.
- modernGraphTool phones may have `variants` and their own number of `samples`.
- Optional `reviewScore`, `reviewLink`, `shopLink`, `price`. Ignore unknown keys, including the misspellings
  seen in the wild (`Sufix`, `suffixes`, `reivaiewScore`). Accept a UTF-8 BOM. Skip a malformed phone, keep the rest.

27,204 entries parsed across 150 databases. The largest file was 326 KB. All sent ETag and Last-Modified. **[verified]**

### 2.4 Measurement files

- Split on CR or LF. Trim. Ignore empty lines and lines starting with `*`.
- Split on whitespace, commas or semicolons. Keep the first two numbers. Drop the line if either is not a number.
- Decode as UTF-8 with replacement characters. Comments are sometimes in other encodings.
- Sort by frequency and drop duplicates. Fewer than 2 rows is an error naming the file.
- Row counts from 160 to 54,559 were seen. Reject files over 8 MB.
- Channels come from the config. A missing channel is normal, all channels missing is an error.
  14 databases use numbered samples: `{file} L1.txt`, `{file} L2.txt` and so on. **[verified]**

### 2.5 Network rules

- Fetch only what the user opens. No prefetching, no crawling.
- User-Agent `squig-effects/{version}`. No personal data in any request.
- At most 4 parallel requests per host, 10 s connect and 20 s total timeout, one retry for timeouts and 5xx.
- Cache in `$XDG_CACHE_HOME/squig-effects/http/`. Site list, config and phone book: use for 24 h, then
  revalidate with ETag. Measurements: use for 30 days, then revalidate. When offline, use stale data and show it.
- A 403 means the owner refuses access. Show "This repo does not allow access from other apps" and an *Open website*
  button. Never work around it.
- Only `http` and `https`. Cap redirects at 5.

### 2.6 Share links

`https://earphonesarchive.squig.link/headphones/?share=5128_DF_Target,Sennheiser_HD490_Pro_(Mixing_Pads)_(center)`

Split at the first `?`. Match the page to a known database, or add it as a custom repo. Percent-decode `share`, split on
commas, and turn underscores into spaces. Because real names may contain underscores, compare names after making the
same change to both sides. Items ending in ` Target` are targets. `Custom Tilt` uses the `bass`, `tilt`, `treble` and
`ear` parameters. Unknown items are reported and skipped. Creating links does the reverse. Newer sites also write
`share=b62_...`, the same list packed in base 62. Read both, write the plain form.

## 3. Graph and EQ maths

Port the website's functions literally, from HarutoHiroki/PublicGraphTool (MIT) `graphtool.js` and `equalizer.js` at commit
`2d04f54`, which build on mlochbaum/CrinGraph. Later versions have a different AutoEQ. The colour formula is the one from
commit `ef77ee2`, which the live site uses. Function names in brackets are the ones to port.

1. **Grid.** Start at 20 and multiply by `2^(1/48)` until the value is at least 20000.
2. **Interpolate** (`Equalizer.interp`) each channel onto the grid, linear in frequency, holding the end values.
   This is the *raw* curve.
3. **Smooth** (`smooth_prep`, `smooth_eval`, `smooth`): penalised spline on log frequency, level 5, scale
   `0.01 * scale_smoothing`. Level 0 disables it.
4. **Average** (`avgCurves`): mean of `10^(dB/20)`, then back to dB.
5. **Normalise** (`normalizePhone`, `find_offset`, `init_normalize`): *dB mode* solves for the offset that gives the
   chosen loudness using the ISO 226 table and free-field array in the source, stopping when a step is below
   0.01 dB. *Hz mode* makes the averaged level at the chosen frequency 60 dB.
6. **Offset and baseline** (`getOffset`, `getBaseline`): add offset and norm, then subtract the baseline curve.
7. **Draw** on a log axis from 20 to 20,000 Hz.

**EQ curve** (`Equalizer.apply`): add the filter response to the *raw* channels, then smooth. The EQ curve keeps the
parent's normalisation, so a bass boost does not shift the rest of the graph.

**Filters**: RBJ biquads (`lowshelf`, `highshelf`, `peaking`, `calc_gains`) at 48 kHz by default. A band with zero
frequency, gain or Q, or one that is disabled, contributes nothing.

**Preamp**: `-(highest summed gain on the grid)`, never above 0, rounded *down* to 0.1 dB. The website can show a
positive preamp when every band cuts. This app deliberately does not.

**AutoEQ** (`autoeq` and its helpers): parent average plus norm against target plus norm. Defaults: 20–15,000 Hz,
Q 0.5–2, gain ±12 dB, 10 bands. Limits as on the site: 20–20,000 Hz, Q 0.1–5, gain ±20 dB, up to 20 bands. It runs on a
worker thread with a cancel button.

**Custom tilt** (`updateDF`): low shelf 164 Hz Q 0.4 (bass), peak 3000 Hz Q 2 (ear), high shelf 4304 Hz Q 0.41
(treble), then `tilt * log2(f)` added to a target of the site's `tiltableTargets`. Such a target always starts with the
site's own values (`default_tilt` and so on, not zero on 33 of 152 sites), and with `dfBaseline` the same target without
adjustments becomes the baseline. modernGraphTool sites define their own filters, presets and first values per target
(`TARGET_CUSTOMIZER`).

**Compensation** (`handleComp`, `updateChannels`), **imbalance warning** (`hasImbalance`) and **preference bounds**
(`loadPrefBounds`, `prepPrefBounds`) follow the source.

**Colours** (`getCurveColor`): HCL with luminance 64, hue spread by curve number, targets grey. Use the same formula so
that a graph looks like the website. Targets are dashed.

Golden tests must agree with the website's JavaScript within 0.01 dB.

## 4. EasyEffects

All of this belongs to one crate, `squig-easyfx`.

### 4.1 Interface facts **[verified]**

- Presets: `$XDG_DATA_HOME/easyeffects/output/{name}.json`. State files:
  `$XDG_CONFIG_HOME/easyeffects/db/*rc`. Autoload rules: `$XDG_DATA_HOME/easyeffects/autoload/output/`.
- Socket: `$XDG_RUNTIME_DIR/EasyEffectsServer`. One command per line, each under 1,024 bytes. Several lines can go in one
  write. Upstream documents it in `local_server.md`.

| Command | Reply |
| --- | --- |
| `load_preset:output:NAME` | none |
| `get_last_loaded_preset:output` | name and newline, empty if none |
| `set_property:output:PLUGIN:N:[left:\|right:]PROP:VALUE` | none |
| `get_property:output:PLUGIN:N:[left:\|right:]PROP` | value and newline, or `error_plugin_not_found`, `error_property_not_found` |
| `global_bypass:1` / `:0` | none |
| `get_global_bypass` | `1` bypassed, `2` active, **no newline** |
| `show_window`, `hide_window` | none |

- A preset took about 0.3 s to load. Rewriting a preset under the same name and loading it again works.
- Non-ASCII preset names work. A name is 1–100 **bytes** with no newline or `/`.
- A preset without `blocklist` fails to load, after the plugin order has already changed.
- With its window closed, EasyEffects does **not** write its state to disk until it quits. With the window open it saves
  every 30 s and when the window closes. `show_window` and `hide_window` in one write force a save in about 50 ms, too
  fast for the window to appear. Files whose values have not changed are not written.
- Effects that were removed from the chain still answer until EasyEffects quits, so asking for each effect does not
  show which ones are active.
- The bands of the mid/side equalizer cannot be read or set over the socket. A preset can set them.
- Loading a preset that changes the chain switches the global bypass off.
- Version: `easyeffects --version` prints `easyeffects 8.3.3`.

### 4.2 Preset written by the app

```json
{
  "output": {
    "blocklist": [],
    "plugins_order": ["equalizer#0"],
    "equalizer#0": {
      "bypass": false, "input-gain": -4.2, "output-gain": 0.0,
      "mode": "IIR", "decramp": "Off", "split-channels": false,
      "balance": 0.0, "pitch-left": 0.0, "pitch-right": 0.0, "num-bands": 1,
      "left":  { "band0": { "type": "Bell", "mode": "APO (DR)", "slope": "x1", "solo": false, "mute": false,
                 "frequency": 105.0, "gain": 3.0, "q": 0.7, "width": 4.0 } },
      "right": { "band0": { "type": "Bell", "mode": "APO (DR)", "slope": "x1", "solo": false, "mute": false,
                 "frequency": 105.0, "gain": 3.0, "q": 0.7, "width": 4.0 } }
    }
  }
}
```

- PK is `Bell`, LSQ/LSC is `Lo-shelf`, HSQ/HSC is `Hi-shelf`. Over the socket, `Type` is a number: 1, 5 and 3.
  `Mode` 6 is `APO (DR)`.
- `APO (DR)` uses the website's formulas. Over 1,500 random filters at 48 kHz the largest difference was under
  0.00000001 dB. EasyEffects clamps Q to at least 0.1. **[verified]**
- `blocklist` is the user's current excluded-apps list, so applying does not change it.
- Disabled bands are left out. An EQ with no active band writes one `Off` band.
- Name: `Squig - {model} - {eq name}`, cleaned as in 5.2 and cut to 100 bytes at a character boundary.

### 4.3 Apply

1. Check that the socket answers and the version is at least 8.2.8.
2. Build and validate the preset in memory (gain ±36, frequency 20–20,000, Q 0.1–100, 1–32 bands).
3. Take a backup (4.4). If it fails, stop. Nothing has changed yet.
4. Write the preset atomically, then send `load_preset`.
5. Poll `get_last_loaded_preset` for up to 5 s, then read back band count, input gain and every band on both channels.
   Tolerance 0.001 relative.
6. On a mismatch, restore the backup and show what differed.
7. If the user ticked *Use automatically with this device*, write the autoload rule (4.6).
8. Show a green message with an *Undo* button that restores this backup.

### 4.4 Backup

EasyEffects offers no way to save a preset or list the chain, so the app rebuilds the state itself. This design was
tested on 35 plugin instances with 2,102 changed settings. **[verified]**

- **Values** are read live with `get_property` for every property of every active plugin. The names come from a table
  generated from EasyEffects' `kcfg` files (GPL-3.0-or-later) and stored in the crate. Properties that answer
  `error_property_not_found` are skipped.
- **Order and blocklist**: force a save, then read `plugins` and `blocklist` in `[StreamOutputs]` of `easyeffectsrc`.
  Commas inside KConfig list items are escaped as `\\,`. `lastLoadedOutputPreset` in `[Presets]` must be the live one.
- **Forcing a save** must not close a window that is open. Change the output gain of any effect by less than 0.000001 dB, so
  that there is something to save, and send `hide_window`. If a file changed, the window was open: send `show_window`.
  Otherwise send `show_window` and `hide_window` in one write. Then put the gain back. If no file changed, stop with
  an error.
- **Mid/side equalizer bands** are read from `equalizerrc` after the save.
- **Global bypass** is part of the state.
- An active plugin that the table does not know stops the backup with an error naming it.

A backup is a folder, `$XDG_DATA_HOME/squig-effects/backups/{YYYY-MM-DDTHH-MM-SS-mmm}/`:

```
manifest.json      app, format version, time, reason (apply, preview, restore),
                   EasyEffects version, last preset name, bypass, chain, blocklist,
                   files that are replaced, files that are created with their SHA-256
state.json         every property value, by plugin and channel
overwritten/       copies of any preset or autoload file about to be replaced
db/                copy of easyeffects/db, only as a last resort for manual recovery
```

Folder permissions 0700. Backups are never removed automatically.

### 4.5 Restore

1. Back up the current state first, so a restore can be undone.
2. Put back files from `overwritten/`. Remove an autoload rule that the app created if it has not been changed since. The
   preset of the EQ stays.
3. Load a skeleton: if the last preset file still has the same chain and blocklist, load it. Otherwise write and load
   `Squig - Restored setup`, holding the chain, the blocklist and, for each plugin, empty objects. Equalizers need
   `left` and `right` with `band0`–`band31`. Plugins with bands need `band0`–`band31` too. The mid/side equalizer needs its
   real bands, so with one in the chain the own skeleton is always used.
4. Read all properties and send `set_property` for those that differ, up to 60 lines per write. Do this twice: a change of
   `numBands` makes EasyEffects switch off the bands above it, also when they already had the right values.
5. Put back the global bypass.
6. Read back, compare and report differences. Bands at or above `numBands` count too, because the user sees them again after
   raising the number.
7. Remove `Squig - Restored setup`. It holds no values, so anybody who chose it later would reset all settings.
   EasyEffects works without the file and forgets its name at the next start.

Empty string values cannot be sent. Skeleton defaults cover them.

### 4.6 Autoload rule

File `{node.name}:{route description}.json` in the autoload folder, with `/` replaced by `_` in both parts:

```json
{ "device": "NODE NAME", "device-description": "NODE DESCRIPTION", "device-profile": "ROUTE DESCRIPTION",
  "preset-name": "Squig - HD490 Pro - My EQ" }
```

Devices come from running `pw-dump`: hardware nodes with media class `Audio/Sink`, joined to their device's `Route`
entry with direction `Output`. The apply dialog lists them and preselects `outputDevice` from `easyeffectsrc`.
Sinks without a route are left out. EasyEffects' own virtual sinks are left out. An existing rule is backed up.

### 4.7 Live preview

- Turning it on takes a backup (reason `preview`), writes and loads `Squig - Live preview`, and creates
  `$XDG_STATE_HOME/squig-effects/preview-active` holding the backup path.
- Edits are sent with `set_property` to both channels, merged and sent at most every 40 ms. Lower the input gain
  before raising bands, and raise it after lowering them, so there is no loud moment.
- Turning it off, or closing the app, restores the backup and deletes the marker.
- Applying while it is on keeps the original backup as the undo point and turns preview off without restoring.
- If the marker exists at startup, the app crashed during preview. Offer *Restore my effects* or *Keep*.
- If the loaded preset changes from outside, stop the preview, say so, and do not restore over the user's choice.

### 4.8 Status

Poll every 2 s while the window is visible: not installed, Flatpak only, too old, not running, running, bypassed, and
the active preset name. *Start EasyEffects* runs `easyeffects --service-mode --hide-window`. Everything except apply,
preview and restore works without EasyEffects.

## 5. Files

### 5.1 Library

```
{library root}/                          default: $XDG_DATA_HOME/squig-effects/library
  earphonesarchive-headphones/
    repo.json                            { "format": 1, "url": "...", "name": "..." }
    Sennheiser HD490 Pro/
      My EQ.squigeq.json
      My EQ.txt                          Equalizer APO text, rewritten on every save
```

There is exactly one root. Per-repo locations are not offered.

```json
{
  "format": 1,
  "name": "My EQ",
  "created": "2026-12-22T16:00:00Z", "modified": "2026-12-22T16:10:00Z",
  "source": { "repo": "earphonesarchive-headphones", "url": "https://earphonesarchive.squig.link/headphones/",
              "brand": "Sennheiser", "model": "HD490 Pro", "file": "Sennheiser HD490 Pro (Mixing Pads) (center)" },
  "target": "5128 DF", "target_adjustments": { "tilt": -1.0 }, "compensation": "KEMAR DF",
  "preamp": { "auto": true, "db": -4.2 },
  "bands": [ { "enabled": true, "type": "PK", "freq": 105.0, "gain": 3.0, "q": 0.7 } ]
}
```

`target_adjustments` and `compensation` are left out when they are not used. Band types are `PK`, `LSQ` and `HSQ`. A file with a newer `format` is shown but not opened. Files the app does not
recognise are left alone and never deleted.

**Changing the root** asks *Move existing EQs* or *Use the new folder as it is*. A move copies everything, compares
sizes and hashes, switches the setting, then deletes only the files it copied. If anything fails the old root stays.
Refuse a root inside the EasyEffects folders, inside the backup folder, or one that is not writable.

### 5.2 Names

Replace `/`, `\` and control characters with `_`. Trim spaces and trailing dots. Turn `.` and `..` and empty names into
`_`. Cut to 120 bytes at a character boundary. If two different names clean up to the same folder, add ` (xxxx)` with
the first 4 hex digits of the SHA-256 of the original name.

### 5.3 Settings

`$XDG_CONFIG_HOME/squig-effects/settings.toml`: library root, favourite and custom repos, last repo, Y scale,
normalisation override (*use repo setting* by default), smoothing level, graph sample rate (48,000), AutoEQ limits, window
size, sidebar width. A broken file is renamed to `settings.toml.broken` and defaults are used, with a message.

All writes are atomic: temporary file in the same folder, flush, rename.

## 6. Interface

Follow EasyEffects 8's own QML (`src/contents/ui` in its repository) for component choice, spacing and icons.
Reusing parts of it is allowed by its licence, with notices kept.

### 6.1 Window

```
+--------------------------------------------------------------------+
| [Effects]          Browse | Equalizer | Library             [menu] |
+--------------------------------------------------------------------+
| frequency graph, full width, height adjustable by dragging         |
+--------------------+-----------------------------------------------+
| list (resizable,   | page content                                  |
| collapsible)       |                                               |
+--------------------+-----------------------------------------------+
| * EasyEffects 8.3.3  preset name        page actions      [Apply]  |
+--------------------------------------------------------------------+
```

- `Kirigami.ApplicationWindow` with `ApplicationHeaderStyle.None` and an `AbstractApplicationHeader`. Default size
  1200x800, minimum 800x560.
- **Header left**: *Effects* button (`system-shutdown-symbolic`), green when active and red when bypassed.
- **Header centre**: checkable tool buttons *Browse* (`audio-headphones-symbolic`), *Equalizer*
  (`view-media-equalizer`), *Library* (`user-bookmarks-symbolic`). Icons only below 40 grid units of width.
- **Header right** overflow menu: Preferences, Shortcuts, Open share link, Copy share link, Export image, About, Quit.
- **Messages**: `Kirigami.InlineMessage` overlay at the bottom centre. Errors stay until closed, others hide after 5 s.
- **Shortcuts**: Ctrl+F search, Ctrl+S save, Ctrl+Return apply, Ctrl+Z / Ctrl+Shift+Z undo and redo,
  Ctrl+B effects on/off, Ctrl+1/2/3 pages, Ctrl+, preferences, Ctrl+Q quit, F11 full screen.

### 6.2 Graph (all pages)

- QML `Shape` with `PathPolyline`, points supplied by Rust. **[verified to render]**
- Background, grid and text use Kirigami's *View* colour set. X ticks as on the site: 20, 30, 40, 50, 60, 80, 100, 150 and
  so on up to 20k. Y scale 20, 30, 40, 50 dB, or *Crinacle* scale.
- Hover shows a vertical line, the frequency and each curve's level. Hovering a list entry highlights its curve.
- Zoom buttons: Full, Bass, Mids, Treble. Labels can be shown on curves.
- Toolbar: Y scale, normalisation mode and value, smoothing, labels, zoom, preference bounds, export PNG or SVG.
- On *Equalizer*: original curve dimmed, EQ curve bright, target dashed, one numbered point per band. Drag left/right for
  frequency, up/down for gain, scroll over a point for Q. Double-click empty space adds a peak band, Delete removes the
  selected one. Shift makes fine steps. Points also work from the keyboard with the arrow keys.

### 6.3 Browse

- **Sidebar**: repo picker (searchable, favourites first, filter by type, *Add repo by URL*), search field, then models
  grouped by brand. Click shows a model and replaces the current one. The `+` button or Ctrl-click adds it.
  Search is fuzzy over brand and name.
- **Content**, two cards. *On the graph*: one row per curve with colour, name, variant picker, L / R / Average, sample
  picker where present, offset, baseline, compensation, hide, remove, imbalance warning, review score, price and links,
  and *Save as a text file* if the site allows downloads (`allowSquigDownload`, `DOWNLOAD.ENABLED`) or the file is the
  user's own. With two or more headphones, *Average* adds the average of all that can be seen.
  *Targets*: the repo's groups as toggle buttons, then the adjustments of a target that allows them: tilt, bass, ear and
  treble boxes (or the site's own filters), presets and *Reset*.
- **Bottom actions**: *Add measurement file*, *Equalize* (opens *Equalizer* for the selected model).
- Always show the repo's name and a link to its website.

### 6.4 Equalizer

- **Sidebar**: *Equalizing* (model and variant), *Target*, then saved EQs for this model with *New EQ*.
- **Content**: horizontal list of bands like EasyEffects: number, gear button, frequency, Q, vertical slider (±20 dB),
  gain value. The gear popup has type (Peak, Low shelf, High shelf), frequency, gain and Q spin boxes with reset
  buttons, *Enabled* and *Remove*.
- Above the bands: number of bands (1–20), preamp with *Automatic* switch, and a warning when manual preamp is too high
  to prevent clipping.
- **Bottom actions**: Live preview, AutoEQ, Flat, Sort, Import APO, Export APO, Export GraphicEQ, Listen, Save, **Apply**.
- **AutoEQ dialog**: target, bands, frequency, gain and Q limits, *Run*. It asks before replacing existing bands.
- **Apply dialog**: preset name, device checkbox with picker, and a note that current effects are replaced and backed up.
- **Listen** panel (closed by default): tone with frequency slider and sweep, pink noise, own audio file, volume (starts at
  12.5%), channel balance, *Stop*. Sound starts with a 200 ms fade. The app plays audio unmodified, since EasyEffects
  applies the EQ.
- Undo covers every EQ change, at least 100 steps. A drag counts as one step.
- Unsaved changes are marked with a dot. Leaving, closing or switching EQ asks *Save*, *Discard* or *Cancel*.

### 6.5 Library

Sidebar lists databases and models that have EQs. The content lists EQs with a small curve, target, date and
actions: Open, Apply, Rename, Duplicate, Export, Delete (asks first, moves to the desktop trash).

### 6.6 Preferences

`KirigamiSettings.ConfigurationView`, as in EasyEffects:

- **Library**: folder with *Change* and *Open folder*.
- **Backups**: list with date, reason and *Restore*, total count and size, *Open folder*, and **Clear backups**, which
  asks first and deletes only folders whose `manifest.json` was written by this app.
- **Graph**: normalisation, smoothing, sample rate, with a note that treble EQ differs by up to about 1 dB between 48 kHz and
  96–192 kHz playback.
- **AutoEQ**: default limits.
- **Repos**: custom repos, refresh the site list, cache size and *Clear cache*.

### 6.7 Empty and error states

Use `Kirigami.PlaceholderMessage` with one action: no repo chosen, no search results, offline without cache, repo
refuses access, measurement missing, no EQ yet, EasyEffects missing or stopped. Each message says what
happened and what to do. Loading over 300 ms shows a spinner. The window never freezes.

### 6.8 Accessibility

Every control is reachable by keyboard, has a name for screen readers, and does not rely on colour alone. Support 100–200%
scaling and long or non-Latin names.

## 7. Code structure

```
Cargo.toml                 workspace, edition 2024
crates/squig-core/         parsing, grid, smoothing, normalisation, biquads, AutoEQ, APO text. No I/O
crates/squig-repo/         site list, engines, config reading, HTTP, cache, share links
crates/squig-easyfx/       socket, presets, property table, backup, restore, autoload, preview
crates/squig-library/      library, names, settings, atomic writes
crates/squig-audio/        tone, noise, file playback
crates/squig-session/      what the app knows and does: state, actions, background work, view data. No Qt
crates/squig-app/          cxx-qt objects, QML, resources, C++ theme file
tools/ee-sandbox.sh        runs a command next to an isolated EasyEffects
tools/golden/              Node scripts that generate golden data
```

Dependencies: `cxx-qt`, `cxx-qt-lib` (feature `qt_full`), `cxx-qt-lib-extras` (for `QApplication`), `cxx-qt-build`, `serde`,
`serde_json`, `toml`, `ureq` (rustls), `url`, `percent-encoding`, `oxc_parser`, `sha2`, `thiserror`, `tracing`,
`pulseaudio`, `symphonia`, `trash`, `time`. Dev: `proptest`, `insta`, `tempfile`. Use current versions and commit `Cargo.lock`.
`pulseaudio` speaks PipeWire's PulseAudio protocol in plain Rust. EasyEffects needs `pipewire-pulse` anyway, so test
sounds need no other package.

- Blocking work runs on worker threads. Results return to Qt with cxx-qt's `CxxQtThread::queue`. Stale results are
  dropped by request number.
- QML holds layout only. Every calculation, rule and file operation is in Rust and has tests.
- `squig-app` stays thin. The interface sends an action by name to `squig-session` and receives one JSON text per part of the
  window. Curves are handed over as point lists, not JSON.
- Library crates return `thiserror` errors. No `unwrap` or `expect` outside tests. No `unsafe` except the cxx bridge and the
  theme call.

### 7.1 Build setup **[verified]**

```rust
// build.rs
use cxx_qt_build::{CxxQtBuilder, QmlModule};
fn main() {
    CxxQtBuilder::new_qml_module(QmlModule::new("io.github.squigeffects").qml_file("qml/Main.qml"))
        .files(["src/bridge.rs"])
        .cpp_file("cpp/dark.cpp")
        .qrc("resources.qrc")
        .qt_module("Widgets")
        .build();
}
```

The page loads from `qrc:/qt/qml/io/github/squigeffects/qml/Main.qml`. Set `QT_QUICK_CONTROLS_STYLE=org.kde.desktop` before
creating the `QApplication`, unless it is already set.

### 7.2 Dark theme **[verified on a light desktop]**

`QStyleHints::setColorScheme` alone does nothing here. After creating the `QApplication` and before the engine, `dark.cpp`
must:

1. set the application property `KDE_COLOR_SCHEME_PATH` to `:/theme/Dark.colors`, a copy of KDE's `BreezeDark.colors`
   placed in the resources (keep its notice);
2. call `QApplication::setPalette` with matching colours;
3. call `styleHints()->setColorScheme(Qt::ColorScheme::Dark)`.

`Kirigami.Theme.backgroundColor` is then `#202326`.

### 7.3 Seeing the interface without a desktop **[verified]**

Run with `QT_QPA_PLATFORM=offscreen`, and unset `WAYLAND_DISPLAY` and `DISPLAY`. `grabImage` from Qt's `QtTest` module, called on
`Controls.Overlay.overlay`, takes a picture of the whole window, dialogs included. Two hidden developer options use it:
`--screenshot PAGE FILE` loads built-in sample data without network access, and `--script FILE` loads a QML file that can
click, type and take pictures.

## 8. Safety rules

1. Development and tests never touch the user's own EasyEffects. Use `tools/ee-sandbox.sh`, which gives EasyEffects
   private folders, bus and PipeWire, without access to sound hardware.
2. The one exception is the final check in phase 7.
3. No backup, no apply.
4. The app deletes only what it created: its backups, its cache, and EQs the user chooses to delete.
5. Everything from the network is untrusted: size limits, cleaned names, no code execution, plain-text display.
6. Do not commit real measurement data. Fixtures are synthetic.

## 9. Risks

| Risk | Handling |
| --- | --- |
| Applying wipes an unsaved chain | 4.4 and 4.5, tested with every plugin in the sandbox |
| Sudden loud sound | Automatic preamp, ordered preview updates, quiet fade-in for test sounds |
| No published terms for squig.link data | On-demand fetching, credit and link, nothing redistributed, no raw data download button. The owner asks the maintainer before announcing |
| Hangout.Audio (Crinacle) refuses access | Shown as unavailable, no workaround |
| EasyEffects changes its interface | Version check, one crate, property table with a regeneration script, unknown plugins stop the backup |
| Site configs differ | Static parsing, defaults, one fixture per oddity |
| Playback at another sample rate | Setting and note. Presets hold filter values, so EasyEffects always computes them at the real rate |
| Kirigami is missing on older distributions | README lists required versions. Startup failure prints which QML module is missing |
| A target made for another rig | Show the repo's rig type beside targets |

## 10. Build phases

Finish a phase, including its exit check, before the next one. Commit in small steps and push to `main` when all checks
pass.

### Phase 1: foundation and core maths
- Workspace, licence headers, `THIRD_PARTY.md`, CI (section 11), window with forced dark theme and empty pages.
- `squig-core`: parser, grid, interpolation, smoothing, averaging, both normalisations, baseline, biquads, preamp, APO text
  in and out, GraphicEQ out.
- `tools/golden`: run the website's functions on synthetic curves and save the results as JSON.
- **Exit:** golden tests within 0.01 dB. The empty window renders dark under a light desktop configuration.

### Phase 2: repos
- Site list, IDs, both engines, config parsing, phone book, measurement loading, cache, share links, custom repos.
- `cargo run -p squig-repo --example survey`: opens one model per database, at most 4 requests at once, and prints failures.
- **Exit:** the survey succeeds for at least 145 databases. Every failure is explained in `docs/REPO_NOTES.md`. Run it at
  most twice in total, then rely on fixtures.

### Phase 3: EasyEffects
- Socket client with a fake server for tests, property table and its generator, presets, backup, restore, apply, autoload,
  preview, status.
- **Exit:** in the sandbox, with every available plugin set to unusual values: apply, read back, restore, and no
  differences. Also: missing socket, EasyEffects quitting half-way, full disk, read-only folder.

### Phase 4: first complete path
- Library, settings, Browse, graph, targets, Equalizer with sliders and popup, save, apply dialog, Preferences with
  backups.
- **Exit:** from the example share link to a verified EQ in the sandboxed EasyEffects, using only the interface.

### Phase 5: EQ parity
- Draggable points, undo, AutoEQ, import and export, live preview, crash recovery, Library page.
- **Exit:** AutoEQ gives the same filters as the website on 10 fixtures. Killing the app during preview, then restarting,
  offers and completes a restore.

### Phase 6: graph parity and listening
- Custom tilt, preference bounds, compensation, samples, imbalance, labels, zoom, image export, uploaded files, listening
  tools.
- **Exit:** every item in section 11.2 has a test or a recorded check.

### Phase 7: finish
- Accessibility pass, error states, performance (a click on a cached model draws within 100 ms, dragging stays smooth),
  README with build steps for Arch, Fedora, Debian and Ubuntu, screenshots made from synthetic data, `.desktop` file and
  icon with an install script for the user's home folder.
- Fresh clone, `cargo build --release`, and a full test run.
- **Final check on the real EasyEffects, once:** read all properties, back up, apply a test EQ with one −1 dB band at
  1 kHz, verify, restore, read all properties again and compare. Delete the test preset. If anything differs, stop,
  report it, and leave the backup in place.
- **Exit:** section 11.3 is complete. Do not tag or publish a release.

## 11. Quality

### 11.1 Every push

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
`cargo deny check licenses`, `tools/qmllint.sh` on all QML. CI runs them on GitHub Actions in an `archlinux` container. CI never
contacts squig.link. Sandbox tests are marked `#[ignore]` and run locally with `tools/ee-sandbox.sh`.

### 11.2 Parity checklist

Several curves and targets, L/R/average, numbered samples, variants, colours, highlight, hide, offsets, baseline, smoothing,
dB and Hz normalisation, five Y scales, hover readout, labels, zoom, imbalance warning, custom tilt, preference bounds,
compensation, uploaded measurements, uploaded targets, average of all headphones, saving a curve as text where the site
allows it, share links in and out, PNG and SVG, review score, price and links, 20 bands, three filter types, band enable,
sort, preamp, AutoEQ with limits, APO import and export, GraphicEQ export, tone with sweep, pink noise, own audio file,
volume, channel balance.

Left out on purpose: site headers, adverts, tutorials, analytics, translated site text, the site's demo song.

### 11.3 Definition of done

- All phases and exit checks are complete, and CI is green on `main`.
- The parity checklist is complete.
- README steps work from a fresh clone.
- No `TODO`, placeholder or disabled feature remains in the interface.
- `docs/MANUAL_CHECK.md` gives the owner a short checklist of things to try by ear and by eye.

## 12. Licences

Ported or copied work keeps its notice in `THIRD_PARTY.md`: PublicGraphTool (MIT, HarutoHiroki, who also asks for
credit to its contributors), CrinGraph (Marshall Lochbaum, permissive), AutoEq (MIT, Jaakko Pasanen, cited by the
website's biquad code), EasyEffects (GPL-3.0-or-later, Wellington Wallace), Breeze colour scheme (LGPL, KDE).
