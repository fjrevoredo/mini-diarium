#!/usr/bin/env zsh
# Quick release smoke test for macOS (critical path).
# Prerequisites:
#   export FENMARK_TEST_DIR=/absolute/test/folder
#   ./build.sh
#   ./disk.sh dmg <Mini-Diarium-X.Y.Z-macos.dmg> "$FENMARK_TEST_DIR/dmg"
#   ditto "$FENMARK_TEST_DIR/dmg/Fenmark.app" "$FENMARK_TEST_DIR/app/Fenmark.app"
#   ./disk.sh eject "$FENMARK_TEST_DIR/dmg"
# Usage:
#   ./quick-smoke.sh [path-to-valid-png]
# Intentionally omits `pipefail`: lib.sh runs `ax dump | grep -q`, where early
# grep exit sends SIGPIPE to unbuffered `ax` output.
set -eu

HERE=${0:A:h}
FIXTURE_IMG=${1:-$HERE/../fixtures/valid-test-image.png}
source "$HERE/lib.sh"

[[ -f "$FIXTURE_IMG" ]] || { echo "Missing valid fixture image: $FIXTURE_IMG" >&2; exit 1; }
[[ -d "$APP" ]] || { echo "Missing app bundle: $APP" >&2; exit 1; }

BIN="$APP/Contents/MacOS/mini-diarium"
[[ -x "$BIN" ]] || { echo "Missing executable: $BIN" >&2; exit 1; }

echo "[smoke] Verifying universal architectures..."
ARCHS="$(lipo -archs "$BIN")"
echo "[smoke] lipo -archs: $ARCHS"
[[ "$ARCHS" == *"x86_64"* && "$ARCHS" == *"arm64"* ]] || {
  echo "Expected universal x86_64 + arm64 binary, got: $ARCHS" >&2
  exit 1
}

echo "[smoke] Verifying code signature..."
codesign --verify --deep --strict "$APP"

mkdir -p "$FT/journals" "$FT/out"
RUN_ID="smoke-$(date +%s)"
JOURNAL_FILE="${RUN_ID}.db"
JOURNAL_NAME="Smoke ${RUN_ID}"
ENTRY_TEXT="Quick smoke entry ${RUN_ID}."

cleanup() {
  quit >/dev/null 2>&1 || true
}
trap cleanup EXIT

echo "[smoke] Starting Fenmark via LaunchServices with MINI_DIARIUM_APP_DIR..."
start

echo "[smoke] Creating fresh journal ($JOURNAL_NAME)..."
mk "$FT/journals" "$JOURNAL_FILE" "$JOURNAL_NAME"

echo "[smoke] Writing entry and waiting for autosave..."
$ax area "$ENTRY_TEXT" sleep 1.2

echo "[smoke] Inserting valid fixture image..."
$ax press "Insert image"
openf "$FIXTURE_IMG" 1.5
$ax dump | grep -qiE 'Image|Attachment' || {
  echo "Expected inserted image element in editor accessibility tree" >&2
  exit 1
}

echo "[smoke] Locking and unlocking journal..."
lock
unlock
$ax wait "$ENTRY_TEXT" 8

echo "[smoke] Creating manual backup..."
prefs Backups
$ax press "Back up now" sleep 1.5
esc
if ! find "$FT/data" "$FT/journals" -name 'backup-*.db' 2>/dev/null | grep -q .; then
  echo "Expected backup-*.db file after manual backup" >&2
  exit 1
fi

echo "[smoke] Checking statistics..."
RAW_COUNT="$(count || true)"
ENTRY_COUNT="$(printf '%s\n' "$RAW_COUNT" | grep -Eo '[0-9]+' | tail -1 || true)"
echo "[smoke] Total entries: ${ENTRY_COUNT:-<none>} (raw: ${RAW_COUNT})"
[[ -n "$ENTRY_COUNT" && "$ENTRY_COUNT" -ge 1 ]] || {
  echo "Expected >= 1 entry, got: ${RAW_COUNT}" >&2
  exit 1
}

echo "[smoke] Capturing screenshot..."
SHOT_FILE="$FT/out/${RUN_ID}.png"
shot "$SHOT_FILE"
[[ -s "$SHOT_FILE" ]] || { echo "Expected non-empty screenshot at $SHOT_FILE" >&2; exit 1; }

echo "[smoke] Quitting cleanly..."
quit
trap - EXIT

echo "macos quick-smoke: PASS ($RUN_ID, entries=$ENTRY_COUNT, screenshot=$SHOT_FILE)"
