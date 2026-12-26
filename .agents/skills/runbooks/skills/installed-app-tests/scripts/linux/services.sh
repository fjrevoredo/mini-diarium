#!/usr/bin/env bash
set -eu
tools=$(cd "$(dirname "$0")" && pwd)
mode=$1
shift
pids=()
trap 'if ((${#pids[@]})); then kill "${pids[@]}" 2>/dev/null || true; wait "${pids[@]}" 2>/dev/null || true; fi' EXIT
trap 'exit' INT TERM

case "$mode" in
  opener)
    # The ready file belongs to this profile and must not survive between sessions.
    rm -f -- "$PROFILE/filemanager-ready"
    /usr/bin/python3 -B "$tools/file-manager.py" &
    pids+=("$!")
    for ((i=0; i<100; i++)); do
      if [[ -f $PROFILE/filemanager-ready ]]; then "$@"; exit; fi
      sleep .03
    done
    ;;
  portal)
    "${TEST_PORTAL_GTK_BIN:-/usr/libexec/xdg-desktop-portal-gtk}" >>"$PROFILE/portal.log" 2>&1 &
    pids+=("$!")
    "${TEST_PORTAL_BIN:-/usr/libexec/xdg-desktop-portal}" >>"$PROFILE/portal.log" 2>&1 &
    pids+=("$!")
    for ((i=0; i<50; i++)); do
      if gdbus call --session --timeout 1 --dest org.freedesktop.DBus --object-path /org/freedesktop/DBus --method org.freedesktop.DBus.NameHasOwner org.freedesktop.portal.Desktop | grep -q true; then
        echo 'Portal owns org.freedesktop.portal.Desktop' >>"$PROFILE/portal.log"
        "$@"
        exit
      fi
      sleep .1
    done
    ;;
esac
echo "Test $mode service did not start" >&2
exit 5
