# Squig Effects

A Linux desktop app for the headphone and earphone measurements on [squig.link](https://squig.link). Compare models on the
same graph as on the website, build an equalizer on that graph, and apply it to
[EasyEffects](https://github.com/wwmm/easyeffects) with one click.

![Two headphones and a target on the graph](docs/browse.png)

## What it does

- **Many repos, one app.** Choose from the list of squig.link sites, add the address of any other one, or open a share
  link.
- **The graph of the website.** Several models and targets, left, right or average, numbered samples, variants,
  normalisation, smoothing, offsets, a baseline, tilt and shelves for targets, preference bounds, zoom, and pictures as PNG
  or SVG. Your own measurement and target files work too.
- **An equalizer you can grab.** Up to 20 bands, with sliders or points on the graph. *AutoEQ* finds the bands for a target.
- **Hear it first.** *Live Preview* changes the sound while you drag. A tone, noise or one of your own files helps to
  find problems by ear.
- **One click to apply.** The equalizer replaces the active effects in EasyEffects. They are backed up first, and *Undo*
  or *Preferences → Backups* brings them back. An equalizer can also load by itself for one sound device.
- **A library.** Equalizers are plain files in one folder that you choose, sorted by repo and model. Import and export
  Equalizer APO text, export GraphicEQ.

![The equalizer](docs/equalizer.png)
![The library](docs/library.png)

## Requirements

- EasyEffects 8.2.8 or later from the packages of your distribution. The Flatpak version cannot be controlled from outside,
  so it is not supported.
- Qt 6.11 or later, Kirigami 6.29 or later, Kirigami Add-ons 1.13 or later.
- Rust 1.97 or later, and a C++ compiler.

| Distribution | Version |
| --- | --- |
| Arch Linux | current |
| Fedora | 45 or later |
| Debian | testing ("forky") or unstable. Debian 13 has EasyEffects 7 |
| Ubuntu | 26.10 or later. Ubuntu 26.04 has EasyEffects 8.1 |

There are no ready-made packages. You build the app yourself, which takes a few minutes.

## Install

**1. Install what it needs.**

Arch Linux:

```sh
sudo pacman -S --needed git base-devel rust qt6-base qt6-declarative qt6-svg qt6-tools kirigami kirigami-addons \
  qqc2-desktop-style breeze-icons easyeffects
```

Fedora:

```sh
sudo dnf install git gcc-c++ cargo rust qt6-qtbase-devel qt6-qtdeclarative-devel qt6-qtsvg qt6-qttools-devel kf6-kirigami \
  kf6-kirigami-addons kf6-qqc2-desktop-style breeze-icon-theme easyeffects
```

Debian and Ubuntu:

```sh
sudo apt install git build-essential pkg-config cargo rustc qt6-base-dev qt6-declarative-dev qt6-svg-plugins \
  qt6-l10n-tools qml6-module-org-kde-desktop qml6-module-org-kde-kirigami qml6-module-org-kde-kirigamiaddons-components \
  qml6-module-org-kde-kirigamiaddons-delegates qml6-module-org-kde-kirigamiaddons-formcard \
  qml6-module-org-kde-kirigamiaddons-settings qml6-module-qtcore qml6-module-qtquick-dialogs qml6-module-qtquick-shapes \
  breeze-icon-theme easyeffects
```

**2. Build and install the app** for your user, without root:

```sh
git clone https://github.com/hassanm0301/squig-effects.git
cd squig-effects
tools/install.sh
```

**3. Start *Squig Effects* from the menu.** EasyEffects has to be running, and the app can start it for you. To have it
running always, turn on *Autostart on login* in the preferences of EasyEffects.

To update, run `git pull` and `tools/install.sh` again. `tools/install.sh --uninstall` removes the app and keeps your
equalizers and backups.

To try it without installing: `cargo run --release -p squig-app`.

## Where things are

| | |
| --- | --- |
| Your equalizers | `~/.local/share/squig-effects/library`, or the folder you choose in *Preferences → Library* |
| Backups of EasyEffects | `~/.local/share/squig-effects/backups`. *Preferences → Backups* restores or clears them |
| Presets for EasyEffects | `~/.local/share/easyeffects/output`, with names that start with `Squig - ` |
| Settings | `~/.config/squig-effects` |
| Downloaded measurements | `~/.cache/squig-effects` |

## Good to know

- Applying replaces **all** active output effects, not only the equalizer. That is why there is always a backup.
- The graph shows filters at 48 kHz. If your device plays at 96 kHz or more, treble bands sound up to about 1 dB
  different from the graph. *Preferences → Graph* has a setting for this.
- Some repos refuse access to other apps. They stay in the list, with a button that opens their website.
- The app is always dark.

## Translating

`tools/translate.sh LANGUAGE`, for example `tools/translate.sh de`, collects all texts in a file in
`crates/squig-app/i18n`. Fill it in with Qt Linguist and build the app again.

## Development

[docs/PLAN.md](docs/PLAN.md) describes how everything works, and [docs/PROGRESS.md](docs/PROGRESS.md) how it was checked.

```sh
cargo test --workspace             # everything that needs no window, network or EasyEffects
tools/checks/interface.sh          # uses the whole window with mouse and keyboard, on made-up data
tools/ee-sandbox.sh cargo test -p squig-easyfx --test sandbox -- --ignored --test-threads=1
```

The last one starts its own EasyEffects in a sandbox. It never touches the one you use.

## Measurement data

Measurements belong to the people who made them. The app shows them straight from their websites, a file at a time and only
when you ask for it. This project does not host, bundle or redistribute them. It is not affiliated with squig.link or
EasyEffects.

## Licence

[GPL-3.0-or-later](LICENSE). [THIRD_PARTY.md](THIRD_PARTY.md) lists the work it builds on.
