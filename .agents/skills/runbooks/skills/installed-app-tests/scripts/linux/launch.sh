#!/usr/bin/env bash
set -eu
tools=$(cd "$(dirname "$0")" && pwd)
: "${TEST_ROOT:?Run setup.sh first}" "${TEST_BINARY:?Run setup.sh first}" "${TEST_DISPLAY:?Run setup.sh first}"
[[ $TEST_DISPLAY =~ ^:[1-9][0-9]*$ && ${1:-} =~ ^[A-Za-z0-9][A-Za-z0-9_-]*$ ]] || exit 2
export PROFILE="$TEST_ROOT/$1"
mkdir -p -- "$PROFILE"/{app,home,webview,tmp,runtime}
chmod 700 "$PROFILE/runtime"
export DISPLAY="$TEST_DISPLAY" GDK_BACKEND=x11 WEBKIT_SKIA_ENABLE_CPU_RENDERING=1
unset WAYLAND_DISPLAY MINI_DIARIUM_E2E MINI_DIARIUM_DATA_DIR
export HOME=$PROFILE/home XDG_CONFIG_HOME=$PROFILE/home/.config
export XDG_DATA_HOME=$PROFILE/home/.local/share XDG_CACHE_HOME=$PROFILE/home/.cache
export XDG_RUNTIME_DIR=$PROFILE/runtime TMPDIR=$PROFILE/tmp
export MINI_DIARIUM_APP_DIR=$PROFILE/app MINI_DIARIUM_WEBVIEW_DATA_DIR=$PROFILE/webview
if [[ ${TEST_EXTRACT:-0} == 1 ]]; then export APPIMAGE_EXTRACT_AND_RUN=1; else unset APPIMAGE_EXTRACT_AND_RUN; fi
case "${2:-driver}" in
  driver) run=(tauri-driver --port "${TEST_PORT:?}" --native-port "${TEST_NATIVE_PORT:?}") ;;
  direct) run=("$tools/binary.sh") ;;
  *) exit 2 ;;
esac
if [[ ${TEST_OPENERS:-0} == 1 ]]; then
  # The app tries these names one after the other to open an address.
  mkdir -p -- "$PROFILE/stub"
  for name in xdg-open gio gnome-open kde-open; do
    install -m 755 "$tools/xdg-open-stub" "$PROFILE/stub/$name"
  done
  export PATH="$PROFILE/stub:$PATH"
  run=("$tools/services.sh" opener "${run[@]}")
fi
if [[ ${TEST_PORTAL:-0} == 1 ]]; then
  export XDG_CURRENT_DESKTOP=X-Generic
  exec dbus-run-session -- "$tools/services.sh" portal "${run[@]}"
fi
exec dbus-run-session --config-file="$tools/private-bus.conf" -- "${run[@]}"
