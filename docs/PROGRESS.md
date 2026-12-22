# Progress

Current phase: **3**. The specification is in [PLAN.md](PLAN.md).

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
