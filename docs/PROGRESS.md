# Progress

All seven phases are **done**. The specification is in [PLAN.md](PLAN.md).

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

## Phase 7: finish — done

Exit check, 2026-12-23, section 11.3 of the specification:

| Point | Evidence |
| --- | --- |
| Phases and exit checks | phases 1 to 6 above |
| CI on `main` | green: formatting, lints, tests, licences and window checks |
| Parity checklist | complete, table in phase 6 |
| README steps from a fresh clone | pass on this computer: `tools/install.sh` takes 69 s, then the app starts, and all 228 tests, the window checks and the sandbox checks pass. The workflow `Distributions` installs, starts, tests and runs the window checks in fresh containers of Arch Linux, Fedora, Debian testing and Ubuntu: all four green (`1f75a60`) |
| No `TODO`, placeholder or disabled feature | none found in code or interface. The keyboard check looks at every control of every page |
| Checklist for ear and eye | [MANUAL_CHECK.md](MANUAL_CHECK.md) |
| Final check on the real EasyEffects | pass, once, on 2026-12-23 with EasyEffects 8.3.3: the test EQ was active, afterwards all 1174 settings, the order of the effects, the blocked apps and the bypass were identical. The test preset is deleted |

Speed, release build, six curves (`tools/checks/speed.qml`): a click on a model that is in the cache draws after 8 ms at
1200x800 and 11 ms at 2560x1440 without a graphics card, and in the next frame (16 ms) with one. Dragging a point takes 5 ms
per move and stays at 60 pictures per second. The limit is 100 ms.

EasyEffects versions, each with all of its effects at unusual values in the sandbox, restored without any difference:
8.2.8 (32 effects, 2042 settings), 8.2.9 (34, 2468) and 8.3.3 (35, 2524).

Notes:

- **The final check showed a trap, which is removed now.** A restore left the preset *Squig - Restored setup* in the list of
  EasyEffects. It holds the order of the effects but no values, so choosing it later would have reset them all. The app now
  deletes it at the end of a restore, and section 4.5 says so. This was proven in the sandbox with a copy of the same setup
  and with all three versions above, not by a second run on the real EasyEffects. After a restart the state is the same
  as before the check, including the name of the last preset.
- To make EasyEffects write its files, a backup moves one gain by less than 0.000001 dB for a moment. The file can keep that
  value until EasyEffects saves the next time. The live value is exact.
- **EasyEffects 8.2.8 is enough**, not 8.2.9 as the specification said. Settings per channel came with 8.2.8, and Fedora and
  Ubuntu ship that version. Sections 1 and 4 are corrected.
- **Bands above the number of bands are restored too.** The specification accepted losing them. A trial with a copy of a real
  setup showed that the user would notice when raising the number again, so a restore now sends differences in two rounds.
- `cargo run -p squig-easyfx --example final_check` compares every setting, preset, rule and saved file before and after. It
  refuses to run outside the sandbox without `--my-own-easyeffects`.
- Every control can be reached with Tab and has a name for screen readers (`tools/checks/keyboard.qml`). The check found that
  the *Display* window never took the keyboard and that three buttons were all called *Reset*.
- The window checks run without the settings of the computer. Animations and icons differ between desktops, which hid two
  mistakes: black icons on the dark window outside of KDE, and checks that were quicker than an animation. The app now looks
  at the icons and takes the light ones of Breeze if the desktop has dark ones.
- Names on the graph no longer cover each other. The website lets them overlap.
- `tools/checks/readme.sh` reads the package commands out of the README, so the `Distributions` workflow tests what people
  really type. It runs when the README, the dependencies or the install script change, or by hand.
- `oxc` stays at 0.158 and the oldest Rust is 1.97, because newer versions of `oxc` need a Rust that Ubuntu does not have.
- The older Kirigami of Debian (6.32) and Ubuntu (6.29) only disturbed the window checks: these used newer functions, and
  expected *AutoEQ…* in a toolbar that had moved it to its menu. The checks now open that menu, and also pass with letters
  that are 25 % larger.
