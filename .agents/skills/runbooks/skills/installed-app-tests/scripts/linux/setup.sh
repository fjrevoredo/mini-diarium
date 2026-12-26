#!/usr/bin/env bash
# Source this file so all tools use the same test sandbox.
fenmark_setup() {
  if [[ $# != 5 || $1 != /* || $2 != /* || ! -x $2 || ! $3 =~ ^:[1-9][0-9]*$ || ! $4 =~ ^[0-9]+$ || ! $5 =~ ^[0-9]+$ || $4 == "$5" ]]; then
    echo 'Usage: source setup.sh ABS_TEST_ROOT ABS_APP_BINARY :DISPLAY DRIVER_PORT NATIVE_PORT' >&2
    return 2
  fi
  for tool in Xvfb openbox tauri-driver WebKitWebDriver dbus-run-session python3 xdotool xwininfo xmessage wmctrl; do
    command -v "$tool" >/dev/null || { echo "Missing tool: $tool" >&2; return 3; }
  done
  mkdir -p -- "$1" || return
  export TEST_ROOT="$(realpath "$1")" TEST_BINARY="$(realpath "$2")"
  export TEST_DISPLAY="$3" TEST_PORT="$4" TEST_NATIVE_PORT="$5"
}
fenmark_setup "$@"
