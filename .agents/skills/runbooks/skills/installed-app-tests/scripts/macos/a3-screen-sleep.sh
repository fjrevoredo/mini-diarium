#!/bin/zsh
# D1 with real display sleep: LAST check, it can lock the Mac. Waits for 300 s without input (at most [minutes=28]), then turns off the display for 10 s.
source ${0:A:h}/lib.sh; end=$(( $(date +%s) + ${1:-28}*60 ))
idle(){ echo $(( $(ioreg -c IOHIDSystem -r -d1 | awk '/"HIDIdleTime"/{print $NF;exit}') / 1000000000 )); }
unlocked(){ ioreg -n Root -d1 | grep -q '"IOConsoleLocked" = No'; }
while (( $(idle) < 300 && $(date +%s) < end )); do sleep 5; done
(( $(idle) >= 300 )) || { echo "SKIP: the maintainer is active"; exit 0; }; unlocked || { echo "SKIP: screen locked"; exit 0; }
u="Screen-off-$RANDOM"; $ax try "Add another entry for this day" sleep .5 area "$u"; pmset displaysleepnow; sleep 10; caffeinate -u -t 2; tail -4 "$APPLOG"
unlocked || { echo "Screen is locked. Check \"$u\" after the maintainer unlocks it."; exit 0; }
unlock; $ax sleep .6 has "$u"
