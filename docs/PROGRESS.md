# Progress

Current phase: **7**. The specification is in [PLAN.md](PLAN.md).

## Phase 1: foundation and core maths — done

Exit check, 2026-12-22:

| Check | Result |
| --- | --- |
| Golden tests within 0.01 dB (`cargo test -p squig-core --test golden`) | pass: grid, interpolation, smoothing, averaging, both normalisations, imbalance, 24 EQs at 4 sample rates, GraphicEQ, colours |
| AutoEQ finds the website's filters (needed in phase 5) | pass: identical on 10 of 10 fixtures |
| Empty window is dark under a light desktop configuration | pass: `--screenshot browse` with `ColorScheme=BreezeLight` gives a `#202326` window |

Notes:

- The golden data was made with `tools/golden/generate.mjs` from PublicGraphTool commits `2d04f54` (maths) and `ef77ee2`
  (colours). It takes about 90 seconds and is only needed when the maths changes on purpose.
- The AutoEQ search follows the original order exactly. It is about 40 times faster (2.3 s instead of 87 s for the ten
  fixtures on one core) because it stops adding up a
  candidate's error once it cannot win.
- `squig-session` was added to the list of crates. It holds the app's behaviour without Qt, so it can be tested.
- `Measurement` files with several samples: the imbalance check compares the averages of each side. The website
  compares the first two samples of the left side there, which looks like an oversight.

## Phase 2: repos — done

Exit check, 2026-12-22:

| Check | Result |
| --- | --- |
| Survey succeeds for at least 145 databases | pass: 146 of 151, run twice (the limit). Do not run it again |
| Every failure is explained | pass: [REPO_NOTES.md](REPO_NOTES.md) |
| First target loads | 143 of 146. The other three databases never uploaded theirs |

Notes:

- **The specification was wrong about targets.** Most databases keep them next to the measurements, not in `targets/`. The
  first survey showed 113 missing targets. Section 2.2 is corrected.
- A 403 is reported even when an older copy is in the cache. A 404 is remembered for a day.
- `squig-library` already has the atomic file writes, because the cache uses them.

## Phase 3: EasyEffects — done

Exit check, 2026-12-22, EasyEffects 8.3.3 in the sandbox
(`tools/ee-sandbox.sh cargo test -p squig-easyfx --test sandbox -- --ignored --test-threads=1 --nocapture`):

| Check | Result |
| --- | --- |
| Every effect at once (35 instances, 2,524 settings, 2,102 set to unusual values): read, apply, read back, restore | pass, no differences. Applying takes 0.07 s, restoring 0.4 s |
| Live preview with 30 changes, then off | pass, no differences |
| EasyEffects killed 0, 3, 8, 15, 30 and 100 ms after the backup, restarted, restored | pass, no differences |
| Full disk (80, 120 and 160 kB, and 8 MB as a counter-check) | pass: an error, nothing changed, no unfinished backup left |
| Read-only preset folder | pass: an error, nothing changed |
| Missing socket | pass: reported as not running |

Notes:

- **Three facts in the specification were wrong or missing**, and sections 4.1, 4.4 and 4.5 are corrected. Removed effects
  still answer on the socket, so the list of active effects must come from disk. The bands of the mid/side equalizer are
  not reachable over the socket, and the first design would have lost them. Loading a preset ends a global bypass.
- Restoring removes an autoload rule that the app created, unless it was changed since. Otherwise the EQ would come
  back as soon as the sound device changes. The preset itself stays.
- The unit tests use a stand-in for EasyEffects (`crates/squig-easyfx/src/fake.rs`), which also serves the tests of other
  crates.
- The sandbox script now passes the location of the Rust tools on, so `cargo` works inside it.

## Phase 4: first complete path — done

Exit check, 2026-12-22, EasyEffects 8.3.3 in the sandbox (`tools/checks/first-path.sh`):

| Check | Result |
| --- | --- |
| Open the example share link from the menu, press *Equalize*, name the EQ, drag a slider, type a gain, save, apply | pass, with mouse and keyboard events only |
| Ask EasyEffects itself what it has loaded | pass: preset name, preamp and the two active bands on both sides |

Notes:

- `tools/checks` holds scripts that use the window like a person does. `Driver.qml` finds controls by their text. The app
  loads a script with the hidden option `--script`. Add `--sample` to use made-up data without network and EasyEffects.
  **Without `--sample` or the sandbox, the app talks to the EasyEffects of the desktop.**
- The check found a real mistake: the desktop style takes over a number after every key, so `-4.5` ended as `-4`. The number
  boxes have their own text field now, like those of EasyEffects.
- A new EQ has 10 peak bands at the octaves from 32 Hz to 16 kHz with gain 0, and is named *My EQ*. If a model has saved
  EQs, *Equalize* opens the newest one.
- Bands with a gain of 0 are not sent to EasyEffects.
- The list on the left can be hidden with a button next to *Effects* or with F9.

## Phase 5: EQ parity — done

Exit check, 2026-12-22, EasyEffects 8.3.3 in the sandbox:

| Check | Result |
| --- | --- |
| AutoEQ finds the website's filters (`cargo test -p squig-core --test golden`) | pass: identical on 10 of 10 fixtures |
| Kill the app during a live preview, start it again, accept the restore (`tools/checks/crash.sh app`) | pass: 47 settings identical |
| The same, with EasyEffects closed before the next start (`crash.sh quit`) | pass: 47 settings identical |
| The same, with both killed at once as in a power cut (`crash.sh power`) | pass: 47 settings identical |
| Points, keys, undo, AutoEQ, files, preview and library with mouse and keyboard (`tools/checks/interface.sh`) | pass at 1200x800 and 800x560 |
| First complete path of phase 4 again | pass |

Notes:

- After a power cut EasyEffects itself has saved an output gain of 0.49999917 instead of 0.5 dB. The comparison in
  `tools/checks/same.py` therefore allows a difference of 0.00001.
- Keys on a point of the graph: arrows move it, with Shift in fine steps, Ctrl+Left and Ctrl+Right go to the next band,
  Page Up and Page Down change the quality, Delete removes it. Ctrl+P switches the live preview.
- An EQ from the library opens even if its repo cannot be reached. The page then says so, and the bands can still be
  edited and applied.
- `--sample --easyeffects` uses made-up data with the real folders and EasyEffects. **It is only for the sandbox.**
- 50 moves of a point take 53 ms in a debug build.
- CI has no PipeWire tools, which showed that a test took the wrong message. The app handles the missing list of devices.

## Phase 6: graph parity and listening — done

Exit check, 2026-12-22: every item of section 11.2 has a test or a recorded check. Tests run with `cargo test --workspace`,
the two window checks with `tools/checks/interface.sh` (passed at 800x560, 960x640 and 1200x800).

| Item of section 11.2 | Test or check |
| --- | --- |
| Several curves and targets | `shows_one_model_or_several`, `shows_what_a_site_shows_first` |
| L, R, average | `shows_sides_and_samples`, `a_single_channel_is_always_shown`, `graph.qml` |
| Numbered samples | `loads_numbered_samples`, `shows_sides_and_samples` |
| Variants | `labels_variants`, `reads_modern_variants`, `changes_curves` |
| Colours | `colors_match` (golden), `changes_curves`, `graph.qml` |
| Highlight, hover readout | `reads_levels_at_the_pointer`, `graph.qml` |
| Hide, offsets, baseline | `changes_curves`, `graph.qml` |
| Smoothing, dB and Hz normalisation | `curves_match` (golden), `normalisation_scale_and_zoom`, `graph.qml` |
| Five Y scales, zoom | `matches_the_website_geometry`, `normalisation_scale_and_zoom`, `graph.qml` |
| Labels | `labels_sit_next_to_their_own_curve`, `names_the_curves`, `graph.qml` |
| Imbalance warning | `curves_match` (golden), `shows_what_the_site_says_about_a_model` |
| Custom tilt | `adjusts_targets_as_the_site_does`, `equalizes_to_an_adjusted_target`, `graph.qml` |
| Preference bounds | `shows_preference_bounds`, `graph.qml` |
| Compensation | `compensates_a_measurement`, `graph.qml` |
| Uploaded measurements and targets | `shows_measurements_from_files`, `equalizes_measurements_from_files`, `keeps_the_targets_of_the_repo_apart_from_files`, `graph.qml` |
| Average of all headphones | `averages_all_headphones`, `graph.qml` |
| Saving a curve as text | `saves_curves_as_text`, `saves_curves_only_where_the_site_allows_it`, `graph.qml` |
| Share links in and out | `opens_the_example`, `created_links_can_be_read`, `opens_a_share_link`, `reads_custom_tilt` |
| PNG and SVG | `saves_the_graph_as_a_picture`, `stays_inside_the_plot`, `graph.qml` (real PNG) |
| Review score, price and links | `reads_extras`, `shows_what_the_site_says_about_a_model` |
| 20 bands, three filter types, enable, sort | `edits_saves_and_reopens_an_eq`, `filters_match` (golden), `inactive_bands_do_nothing`, `keeps_the_selection_on_its_band` |
| Preamp | `auto_preamp_prevents_clipping`, `preamp_follows_the_bands_until_it_is_set` |
| AutoEQ with limits | `autoeq_finds_the_same_filters` (golden), `options_stay_inside_the_limits`, `searches_for_an_eq`, `interface.qml` |
| APO import and export, GraphicEQ export | `reads_back_what_it_wrote`, `writes_the_website_format`, `graphic_eq_peaks_at_zero`, `exchanges_eqs_with_other_programs` |
| Tone with sweep | `sweeps_up_and_down`, `keeps_the_tone_in_its_range`, `a_sweep_stops_where_it_is`, `graph.qml` |
| Pink noise | `all_octaves_are_equally_loud`, `plays_a_tone_and_noise`, `graph.qml` |
| Own audio file | `plays_a_file_and_goes_to_other_places`, `plays_a_file`, `explains_files_that_do_not_play` |
| Volume, channel balance | `follows_volume_and_balance_without_clicks`, `limits_volume_and_balance`, `graph.qml` |

Recorded check of the sound, EasyEffects 8.3.3 in the sandbox
(`tools/ee-sandbox.sh cargo test -p squig-audio --test sandbox -- --ignored`): the level of a test tone behind EasyEffects
matches the curve that the graph shows for the EQ within 0.02 dB at 50, 1000, 3300 and 12000 Hz. Volume and balance are
exact.

Notes:

- **The specification missed two functions of the website**, the average of all headphones and saving a curve as text.
  Both are built and added to sections 6.3 and 11.2. Saving is only offered where the site allows it (15 of the 152 configs).
- **The specification was silent about first values.** 33 of 152 databases show their adjustable target with a tilt or bass
  that is not zero, and 33 use the plain target as a baseline. Section 3 is corrected.
- The average uses the curves as they are drawn. The older website averages them before normalising, so there a louder
  measurement counts more. The result can differ a little from that website.
- Several shown models are averages of both sides, so every model has one name on the graph. Tilt goes up to ±6 dB per
  octave, the other adjustments to ±24 dB.
- The user's own files belong to the open repo, because its targets apply to them. They stay in the list until the app is
  closed and are left out of share links. A repo can never make the app read a file of the computer.
- Test sounds go through PipeWire's PulseAudio service with the `pulseaudio` crate instead of `cpal`. That needs no other
  package, because EasyEffects depends on `pipewire-pulse` itself. AAC files are not supported because of patents.
- Balance makes one side quieter instead of the other one louder, so it cannot distort.
- The new window check found two real mistakes: Ctrl+F did nothing while the search field was visible, and Ctrl+click
  replaced the shown model instead of adding one.
