#!/usr/bin/env bash
set -eu
: "${TEST_ROOT:?Run setup.sh first}" "${TEST_DISPLAY:?Run setup.sh first}"
number=${TEST_DISPLAY#:}
[[ $TEST_DISPLAY =~ ^:[1-9][0-9]*$ ]] || exit 2
if [[ -e /tmp/.X"$number"-lock || -e /tmp/.X11-unix/X"$number" ]]; then
  echo "Display $TEST_DISPLAY is already in use" >&2
  exit 3
fi
export DISPLAY=$TEST_DISPLAY
Xvfb "$DISPLAY" -screen 0 "${TEST_SCREEN:-1280x1024x24}" -nolisten tcp >"$TEST_ROOT/xvfb.log" 2>&1 &
xvfb=$!
wm=
trap '[[ -z $wm ]] || kill "$wm" 2>/dev/null || true; kill "$xvfb" 2>/dev/null || true; wait' EXIT
trap 'exit' INT TERM
for ((i=0; i<100; i++)); do
  [[ -S /tmp/.X11-unix/X"$number" ]] && break
  kill -0 "$xvfb" 2>/dev/null || exit 4
  sleep .05
done
openbox >"$TEST_ROOT/openbox.log" 2>&1 &
wm=$!
wait "$xvfb"
