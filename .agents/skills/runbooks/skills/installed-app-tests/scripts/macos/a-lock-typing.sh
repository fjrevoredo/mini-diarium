#!/bin/zsh
# D1: [rounds=10] type a unique text, post the lock notification, unlock, look for the text. Journal must be open.
source ${0:A:h}/lib.sh; ok=0; n=${1:-10}
for i in {1..$n}; do
  u="Text$i-$RANDOM äöü End$i"; $ax try "Add another entry for this day" sleep .5
  if (( i % 3 == 0 )); then $ax area "Body $i" type "Title (optional)" "$u" note com.apple.screenIsLocked wait "Unlock Journal" 6
  else $ax area "$u" note com.apple.screenIsLocked wait "Unlock Journal" 6; fi || echo "round $i: NOT LOCKED"
  unlock >/dev/null; $ax sleep .6 dump | grep -qF "$u" && ok=$((ok+1)) || echo "round $i: TEXT MISSING"
done
echo "passed $ok of $n"; grep -c "auto-locked due to screen lock" "$APPLOG"
echo "control:"; $ax note com.example.fenmark.invented sleep 1.5; $ax dump | grep -q '^Button | Lock journal' && echo "still unlocked: correct" || echo "LOCKED: wrong"
