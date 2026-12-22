# Squig Effects: project plan

A Linux desktop app that browses squig.link measurement databases, shows the same graph as the
website, lets you build a parametric EQ on it, and applies that EQ directly to EasyEffects.

Findings marked **[verified]** were checked on 2026-12-22 against the live sites, EasyEffects 8.3.3
(source and a running instance, read-only queries) or the lsp-dsp-units source. Anything marked
**[to verify]** is an assumption that a phase 0 task must settle.

## 1. Decisions

| Topic | Decision |
| --- | --- |
| Language | Rust everywhere, no C++ or JavaScript in the app |
| GUI | egui / eframe, with a custom-painted graph |
| EasyEffects | Required, native package, version 8 or later. It must be running to apply an EQ |
| Feature scope | Parity with the website (section 3) |
| Apply behaviour | Write a preset holding this EQ and load it, which replaces the current output chain. Back up whatever is overwritten |
| Library | One user-chosen root, one folder per repo, one subfolder per model |
| Distribution | Public source repo. Users build it themselves with Cargo |
| Licence | GPL-3.0-or-later |

Not in scope: Flatpak EasyEffects, EasyEffects 7 and older, microphone (input) effects, Windows/macOS,
hosting or redistributing measurement data.

## 2. How the pieces work

### 2.1 Squiglink repos

- `https://squig.link/squigsites.json` lists the sites: 125 entries, 151 databases. **[verified]**
- `urlType` gives the base URL: `subdomain` is `https://{username}.squig.link`, `labFolder` is
  `https://squig.link/lab/{username}`, `root` is `https://squig.link`, and `altDomain` carries its own URL.
  Each entry's `dbs[].folder` is appended. **[verified]**
- `data/phone_book.json` lists brands and models. 150 of 151 were present and parsed, holding about
  27,200 model entries. The largest was 326 KB. All 150 sent ETag and Last-Modified. **[verified]**
- Measurements are text files, usually `data/{file} L.txt` and `data/{file} R.txt`. Targets are
  `data/targets/{name} Target.txt`. **[verified]**
- `?share=` in a page URL is a comma-separated list of file names with spaces turned into underscores.

Two site engines are in use:

| Engine | Detect by | Measurements |
| --- | --- | --- |
| CrinGraph and forks (nearly all) | `config*.js` with `DIR = "data/"` | `DIR` + file |
| modernGraphTool (4 databases seen) | `const CONFIG = {` with a `PATH` block | `data/phones/` + file |

One sampled measurement per database gave data for 142 of 150 with CrinGraph rules. Of the other eight,
four are modernGraphTool (files confirmed under `data/phones/` on the three I checked), three are
graph.hangout.audio, which answers 403, and one (`lab/hana`) lists files that return 404. **[verified]**

### 2.2 Graph maths to reproduce

Order matters. This is the website's pipeline:

1. Parse the text. Skip `*` comments, accept tab, space or comma separators, keep columns 1 and 2.
2. Interpolate onto the site's common frequency grid (1/48 octave), linear in frequency.
3. Smooth each channel with the penalised spline from CrinGraph (level 5 by default).
4. Average channels as amplitude (`10^(dB/20)`), not as dB.
5. Normalise, either to 60 dB loudness (ISO 226 based, solved iteratively) or at a frequency such as
   500 Hz. The mode and value are per-site settings. An EQ curve inherits its parent's normalisation.
6. Apply the per-curve offset, then subtract the baseline if one is set.
7. Draw on a log frequency axis from 20 Hz to 20 kHz.

EQ is applied to the raw curve before smoothing, using RBJ cookbook biquads (PK, low shelf, high shelf)
at 48 kHz.

### 2.3 EasyEffects 8

- Output presets are JSON in `$XDG_DATA_HOME/easyeffects/output/{name}.json`. Older guides that mention
  `~/.config/easyeffects/output` describe earlier versions. **[verified]**
- Control is through a Unix socket at `$XDG_RUNTIME_DIR/EasyEffectsServer`, one text command per line,
  for example `load_preset:output:NAME`, `get_last_loaded_preset:output`,
  `get_property:output:equalizer:0:numBands` and
  `set_property:output:equalizer:0:left:band0Gain:1.5`. It is documented upstream. **[verified]**
- `load_preset` and `set_property` send no reply, so success must be read back. **[verified]**
- Equalizer limits: 32 bands, gain within ±36 dB, input gain within ±36 dB. **[verified]**
- Band mode `APO (DR)` uses the same formulas as the website. Over 1,500 random filters at 48 kHz the
  largest difference was under 0.00000001 dB. EasyEffects clamps Q to at least 0.1. **[verified]**

Mapping:

| Website | EasyEffects band |
| --- | --- |
| PK | type `Bell`, mode `APO (DR)`, slope `x1` |
| LSQ (exported as LSC) | type `Lo-shelf`, mode `APO (DR)`, slope `x1` |
| HSQ (exported as HSC) | type `Hi-shelf`, mode `APO (DR)`, slope `x1` |
| Preamp | equalizer `input-gain` |

Preset shape (shortened; every band up to `num-bands` must exist in both channels):

```json
{
  "output": {
    "blocklist": [],
    "plugins_order": ["equalizer#0"],
    "equalizer#0": {
      "bypass": false, "input-gain": -4.2, "output-gain": 0.0,
      "mode": "IIR", "decramp": "Off", "split-channels": false,
      "balance": 0.0, "pitch-left": 0.0, "pitch-right": 0.0,
      "num-bands": 1,
      "left":  { "band0": { "type": "Bell", "mode": "APO (DR)", "slope": "x1", "solo": false,
                 "mute": false, "frequency": 105.0, "gain": 3.0, "q": 0.7, "width": 4.0 } },
      "right": { "band0": { "...": "same as left unless channels are split" } }
    }
  }
}
```

## 3. Features

**Browse.** Repo list with type filter (IEM, headphone, earbud, 5128), favourites, custom repo URL, paste a
share link, search by brand and model, variants, review score, price and links where the repo has them.

**Graph.** Several models and targets at once, L/R/average, multiple samples, colours, hide, per-curve
offset, baseline, smoothing, dB or Hz normalisation, Y scale choices, hover readout, channel imbalance
warning, labels, zoom ranges, PNG and SVG export, share link export, uploaded measurement files.

**Targets.** The repo's own targets, custom tilt / bass / treble / ear gain, and preference bounds where the
repo provides them.

**EQ.** Up to 20 bands as on the site (EasyEffects would allow 32), edited in a table or by dragging points
on the graph. Per-band enable, sort, automatic preamp with manual override, undo and redo, AutoEQ to a
target with frequency, gain and Q limits, import and export of Equalizer APO text, GraphicEQ export.

**Listening tools.** Tone generator with sweep, pink noise, channel balance and playback of the user's own
audio file. The site's demo song is not shipped.

**EasyEffects.** Status indicator, apply, bypass toggle for A/B comparison, live preview, backup and restore.

**Settings.** Library root, backup folder and its size, **Clear backups**, cache size and clear, repo refresh,
sample rate used for the graph, theme, scale.

Parity is measured against HarutoHiroki's PublicGraphTool, the fork behind the example repo. Site
decoration (headers, adverts, tutorials, analytics) is left out.

## 4. EQ library and backups

```
<library root>/                          chosen in Settings
  earphonesarchive-headphones/           one folder per database
    repo.json                            URL and display name
    Sennheiser HD490 Pro/                one folder per model
      My EQ.squigeq.json                 editable source of truth
      My EQ.txt                          Equalizer APO text, for other tools
```

- There is exactly one root. Per-repo locations are not offered.
- Folders are per *database*, not per site: one owner can have separate IEM and headphone databases.
- The variant (pads, position, sample), target and normalisation are stored inside the EQ file.
- Changing the root offers *move existing library* or *start using the new folder*. A move copies, checks,
  then removes the old files. Nothing is deleted if any copy fails.
- Applying writes `$XDG_DATA_HOME/easyeffects/output/Squig - {model} - {eq}.json`. EasyEffects only reads
  presets there, so the library cannot replace that folder.

**Backups** go to `$XDG_DATA_HOME/squig-effects/backups/{timestamp}/` with a `manifest.json`:

- the preset file, if one with the same name is being overwritten;
- the live EasyEffects state from before the load, because the current chain may never have been saved
  as a preset and loading replaces it.

If a backup cannot be written, the apply stops. **Clear backups** shows the count and size, asks for
confirmation, and deletes only folders that carry the app's manifest.

## 5. Architecture

```
crates/
  squig-core/      pure logic, no I/O: parsing, curve maths, biquads, AutoEQ, APO text
  squig-repo/      site list, engines, config reading, HTTP, disk cache
  squig-easyfx/    preset JSON, socket client, detection, backup and restore
  squig-library/   library layout, safe names, atomic writes, settings
  squig-audio/     tone, noise and file playback
  squig-app/       egui application
```

- `squig-core` does no I/O, so all the maths can be tested against the website's own output.
- Network, AutoEQ and disk work run on worker threads and report back over channels. The UI thread never
  blocks.
- Each site engine sits behind one trait: config, phone book, measurement, targets.
- Site configs are JavaScript. They are read with a JS **parser** and only literal values are taken. Remote
  code is never executed.

Likely crates: `eframe`, `serde_json`, `reqwest` (rustls) or `ureq`, `oxc_parser`, `directories`, `rfd` (portal
file dialogs), `cpal`, `symphonia`, `thiserror`, `tracing`, `insta`, `proptest`. Versions are pinned at phase 1.

## 6. Risks and hurdles

Ordered by how much damage they could do.

| # | Problem | Plan |
| --- | --- | --- |
| 1 | **Loading a preset wipes the user's effect chain**, including one never saved as a preset. The socket has no "save preset" and no "list plugins" command | Mandatory backup before apply. Combine live values read through `get_property` with a copy of `$XDG_CONFIG_HOME/easyeffects/db/*rc`. How soon those files reflect live changes is **[to verify]** |
| 2 | **Loud output.** Boosting without preamp clips, and test tones can hurt | Automatic negative preamp from the combined response peak, warn on manual override, tone starts quiet with a fade |
| 3 | **A bad preset half-applies.** EasyEffects sets the plugin order first, then rejects a missing `blocklist` or band | Validate against a strict model before writing, write atomically, read values back, restore on mismatch |
| 4 | **Loading a preset also replaces the excluded-apps list** | Carry the current blocklist into the preset. Read it from the config file |
| 5 | **Sample rate.** The site assumes 48 kHz. For a 6 dB filter at 10 kHz the real response at 96–192 kHz differs by up to about 1 dB | Default to 48 kHz for parity, offer the device rate as an option, and show a note when they differ |
| 6 | **Permission to use the data.** I found no published terms for squig.link data. Some repos set `allowSquigDownload = false` | Fetch only what the user opens, credit and link the repo, never bundle or bulk-download data, no raw download button where a repo disables it. Ask the squig.link maintainer before announcing the app |
| 7 | **graph.hangout.audio (Crinacle) refuses direct file access** | Treat as deliberate. Show "not available in this app" with a link. No workaround without permission |
| 8 | **Repos differ.** Missing R or L channel, `L1`/`R1` samples (14 databases), other engine, odd keys such as `Sufix`, 160 to 54,559 rows per file, non-UTF-8 comments | Tolerant parser, unknown keys ignored, size limits, fixture for each oddity, a clear message naming the file that failed |
| 9 | **Configs are JavaScript, not data**, and vary by site | Static parse, documented defaults when a value is missing, targets that fail to load are greyed out |
| 10 | **EasyEffects can change** its socket, preset or config format | Everything stays in `squig-easyfx`. Check the version at start, test against recorded presets, refuse unknown layouts rather than guess |
| 11 | **Graph does not match the site** because of a step order or rounding difference | Golden tests: run the website's functions on fixtures, compare within 0.01 dB |
| 12 | **AutoEQ gives different filters** after porting, since it is a greedy search | Port literally first and compare filter by filter. Optimise later |
| 13 | **Names as paths.** Models contain `/`, brackets and non-Latin text. `load_preset` allows 1–100 bytes and no newline | One sanitiser with a short hash on collision, reject `..`, property tests |
| 14 | **egui limits.** No bundled CJK font, non-native look, weaker accessibility than Qt or GTK | Load a system CJK font through fontconfig, keyboard access for every control, AccessKit on |
| 15 | **Double EQ.** Test audio also passes through EasyEffects | Play tones unmodified and let EasyEffects apply the EQ |
| 16 | **Autoload.** EasyEffects can load another preset when the output device changes | Detect that the active preset changed and show it. Do not fight it |
| 17 | **Flatpak EasyEffects** keeps its socket in the sandbox's private temp folder and its presets under `~/.var/app` | Detect it and explain that the native package is needed |

EQ cannot make one headphone sound exactly like another. Fit, unit variation and measurement rigs differ,
and a target made for one rig should not be mixed with measurements from another. The app labels the rig
type and warns on a mismatch when the repo states it.

## 7. Phases

Each phase ends with something usable and its exit check.

**0. Prove the risky parts.** Small throwaway programs.
- Load a generated preset in an isolated EasyEffects instance, read every band back, compare.
- Settle the backup method: when config files are flushed, and whether a chain of several plugins can be
  restored fully.
- Find the first 8.x release with the commands used here.
- Produce golden data by running the website's functions on saved fixtures.
- *Exit: apply and restore round-trip with no lost settings.*

**1. Core.** Workspace, CI, parser, grid, smoothing, averaging, normalisation, biquads, preamp, APO text.
- *Exit: golden tests pass within 0.01 dB.*

**2. Repos.** Site list, both engines, config reader, cache with ETag, share links.
- *Exit: a manual survey command opens one model in every reachable repo and lists the failures.*

**3. First usable app.** Browse, graph, targets, manual EQ, library, settings, apply with backup and restore,
Clear backups.
- *Exit: from the example share link to a working EQ in EasyEffects without leaving the app.*

**4. EQ parity.** AutoEQ, draggable points, undo, imports, GraphicEQ export, live preview over the socket.
- *Exit: AutoEQ matches the website on the fixture set.*

**5. Graph parity.** Custom tilt, preference bounds, baseline, multi-sample, imbalance, labels, image export,
uploads, compensation.
- *Exit: side-by-side comparison with the website on five varied repos.*

**6. Listening tools and release.** Tone, noise, balance, file playback, offline behaviour, build guide for
Arch, Fedora and Debian/Ubuntu, tagged release.

Phases 1 and 2 are independent after phase 0. Phase 3 needs both.

## 8. Testing

- **Unit and property tests** for parsing, names, biquads and preset validation.
- **Golden tests** comparing with the website's JavaScript. Node is a development-only tool for
  regenerating them, not needed to build or test.
- **Fake EasyEffects socket** for client tests, including no reply, partial reply and disconnect.
- **Real EasyEffects test**, opt-in, on a private D-Bus session with separate XDG folders and its own PipeWire.
  Tests never touch the user's running instance.
- **Fixtures** are small synthetic files that imitate each oddity. Real measurements are not committed.
- CI runs format, clippy, tests and dependency licence checks. It never contacts squig.link.

## 9. Licensing

The app is GPL-3.0-or-later. Ported code keeps its notices in `THIRD_PARTY.md`:
CrinGraph (0BSD-style permission text, Marshall Lochbaum), PublicGraphTool (MIT, HarutoHiroki, who also asks
for credit to contributors) and AutoEq (MIT, Jaakko Pasanen), which the website's biquad code cites.

## 10. Open questions

1. Should apply also set an EasyEffects autoload rule, so the EQ returns with its output device?
   Assumed: no for the first release.
2. Should left and right be allowed different EQs? Assumed: no, as on the website.
3. Will squig.link's maintainer agree to third-party access? To be asked before any announcement.
