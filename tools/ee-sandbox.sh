#!/usr/bin/env bash
# Runs a command next to an isolated EasyEffects.
# Private home, XDG folders, D-Bus session and PipeWire; no sound hardware.
# Usage: tools/ee-sandbox.sh COMMAND [ARGS...]
# The command sees the sandbox through the usual XDG_* variables. EE_SANDBOX_PID is the process of EasyEffects.
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail

if [[ "${EE_SANDBOX_INNER:-}" != 1 ]]; then
  [[ $# -gt 0 ]] || { echo "usage: $0 COMMAND [ARGS...]" >&2; exit 2; }
  for tool in dbus-run-session pipewire wireplumber pw-cli easyeffects; do
    command -v "$tool" >/dev/null || { echo "missing: $tool" >&2; exit 3; }
  done

  # Unix socket paths are limited to 108 bytes, so this must stay short.
  box=$(mktemp -d /tmp/squig-ee.XXXXXX)
  # EasyEffects may still be writing while it shuts down, so retry for a moment.
  cleanup() {
    [[ "$box" == /tmp/squig-ee.* ]] || return 0
    # The command may have started EasyEffects again.
    for environment in /proc/[0-9]*/environ; do
      if grep -qsz "^EE_SANDBOX=$box\$" "$environment" 2>/dev/null; then
        environment=${environment#/proc/}
        kill -9 "${environment%/environ}" 2>/dev/null || true
      fi
    done
    for _ in {1..25}; do
      rm -rf -- "$box" 2>/dev/null && return 0
      sleep 0.2
    done
    echo "could not remove $box" >&2
  }
  trap cleanup EXIT
  mkdir -p "$box"/{run,config/wireplumber/wireplumber.conf.d,data,cache,state,home}
  chmod 700 "$box/run"
  cat >"$box/config/wireplumber/wireplumber.conf.d/90-no-hardware.conf" <<'CONF'
wireplumber.profiles = {
  main = {
    hardware.audio = disabled
    hardware.bluetooth = disabled
    hardware.video-capture = disabled
  }
}
CONF

  # No service directories: the bus must not start portals or wallets, which would outlive the sandbox.
  cat >"$box/bus.conf" <<'CONF'
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>unix:tmpdir=/tmp</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
CONF

  status=0
  env -u DISPLAY -u WAYLAND_DISPLAY -u PIPEWIRE_REMOTE -u PULSE_SERVER -u DBUS_SESSION_BUS_ADDRESS \
    HOME="$box/home" XDG_RUNTIME_DIR="$box/run" XDG_CONFIG_HOME="$box/config" XDG_DATA_HOME="$box/data" \
    XDG_CACHE_HOME="$box/cache" XDG_STATE_HOME="$box/state" QT_QPA_PLATFORM=offscreen \
    CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
    EE_SANDBOX="$box" EE_SANDBOX_INNER=1 \
    timeout "${EE_SANDBOX_TIMEOUT:-120}" dbus-run-session --config-file="$box/bus.conf" -- bash "$0" "$@" || status=$?
  exit "$status"
fi

log="$EE_SANDBOX"
stop_all() {
  local pids
  pids=$(jobs -p)
  [[ -n "$pids" ]] || return 0
  # shellcheck disable=SC2086
  kill $pids 2>/dev/null || true
  for _ in {1..30}; do
    # shellcheck disable=SC2086
    kill -0 $pids 2>/dev/null || return 0
    sleep 0.1
  done
  # shellcheck disable=SC2086
  kill -9 $pids 2>/dev/null || true
}
trap stop_all EXIT
pipewire >"$log/pipewire.log" 2>&1 &
for _ in {1..50}; do [[ -S "$XDG_RUNTIME_DIR/pipewire-0" ]] && break; sleep 0.1; done
wireplumber >"$log/wireplumber.log" 2>&1 &
sleep 0.8
pw-cli create-node adapter '{ factory.name=support.null-audio-sink node.name=sandbox_sink media.class=Audio/Sink object.linger=true audio.position=[FL FR] }' >/dev/null 2>&1 || true
if pw-cli ls Node | grep -q alsa; then
  echo "sandbox can see sound hardware, refusing to continue" >&2
  exit 4
fi

easyeffects --service-mode --hide-window >"$log/easyeffects.log" 2>&1 &
export EE_SANDBOX_PID=$!
for _ in {1..150}; do [[ -S "$XDG_RUNTIME_DIR/EasyEffectsServer" ]] && break; sleep 0.1; done
if [[ ! -S "$XDG_RUNTIME_DIR/EasyEffectsServer" ]]; then
  echo "EasyEffects did not start:" >&2
  tail -20 "$log/easyeffects.log" >&2
  exit 5
fi

status=0
EE_SANDBOX_INNER='' "$@" || status=$?
exit "$status"
