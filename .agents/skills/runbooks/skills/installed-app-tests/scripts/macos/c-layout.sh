#!/bin/zsh
# D7: <output folder> pictures and control frames in dark and light theme at three widths. Sets the theme to Auto at the end.
source ${0:A:h}/lib.sh; o=${1:?output folder}; mkdir -p "$o"
theme(){ menu Preferences; pick Theme "$1"; esc; }
for t in Dark Light; do theme $t; for wh in "600 780" "800 780" "1480 920"; do
  p="$o/$t-${wh%% *}"; echo "== $t $wh"; $ax size ${=wh} sleep .3 frames; shot $p-main.png
  prefs Backups; $ax frames; shot $p-backups.png; esc; menu Statistics; shot $p-stats.png; esc; menu Export; $ax frames; shot $p-export.png; esc
done; done; theme Auto; $ax size 800 780
