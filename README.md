# Squig Effects

A Linux desktop app for browsing [squig.link](https://squig.link) headphone and earphone measurements,
building a parametric EQ on the graph, and applying it directly to
[EasyEffects](https://github.com/wwmm/easyeffects).

> **Status: planning.** There is nothing to run yet. See the [project plan](docs/PLAN.md).

## Planned features

- Browse many squiglink repos from one place, or paste a share link
- The same graph as the website: targets, normalisation, smoothing, channels, baseline, custom tilt
- Manual EQ with draggable points, and AutoEQ to a target
- One-click apply to EasyEffects, with a backup of what it replaces
- A local EQ library, organised by repo and model
- Import and export of Equalizer APO text

## Requirements

- Linux with PipeWire
- EasyEffects 8 or later, installed as a native package and running (Flatpak is not supported)
- A Rust toolchain, since you build the app yourself

Build instructions will be added with the first working version.

## Measurement data

Measurements belong to the people who made them. This project does not host, bundle or redistribute them, and
it is not affiliated with squig.link or EasyEffects.

## Licence

[GPL-3.0-or-later](LICENSE)
