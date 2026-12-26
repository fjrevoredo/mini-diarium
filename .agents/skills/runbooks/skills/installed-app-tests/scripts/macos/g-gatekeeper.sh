#!/bin/zsh
# D9: <Fenmark.app> <new folder in FENMARK_TEST_DIR> copies the app, adds a browser-like quarantine mark, records the checks, runs the documented xattr -cr.
src=${1:?app}; to=${2:?new folder}; [[ -e $to ]] && { echo "$to exists already"; exit 1; }; mkdir -p "$to"; A="$to/Fenmark.app"; ditto "$src" "$A"
find "$A" -print0 | xargs -0 -n1 xattr -w com.apple.quarantine "0083;$(printf %x $(date +%s));Safari;$(uuidgen)"
checks(){ codesign -dv "$A" 2>&1; codesign --verify --deep --strict "$A"; echo "verify rc=$?"; spctl --assess -vv "$A"; echo "spctl rc=$?"; echo "quarantined items: $(xattr -r "$A" | grep -c quarantine)"; }
echo "== with quarantine"; checks; xattr -cr "$A"; echo "== after xattr -cr"; checks
echo "Start it only with start from lib.sh: start \"$A\" <new data folder>"
