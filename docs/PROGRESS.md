# Progress

Current phase: **6**. The specification is in [PLAN.md](PLAN.md).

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
