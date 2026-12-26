#!/bin/zsh
# D2: <huge.json> [seconds …=0.1 1 9] one import for each time, stopped by the lock notification after that time. Journal must be open.
source ${0:A:h}/lib.sh; f=${1:?file}; shift; (( $# )) || set -- 0.1 1 9; before=$(count); echo "before: $before"
for d in "$@"; do
  impo "Mini Diary" "$f"; $ax wait "Entries:" 6 sleep $d; $ax dump | grep -E 'ProgressInd|Entries:'
  $ax note com.apple.screenIsLocked wait "Unlock Journal" 8 sleep .5 has "import stopped"; unlock >/dev/null
  [[ "$(count)" == "$before" ]] && echo "count unchanged" || echo "COUNT CHANGED"
done
