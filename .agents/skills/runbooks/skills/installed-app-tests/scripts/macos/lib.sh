# Shell functions for zsh. Use: export FENMARK_TEST_DIR=/absolute/folder; source lib.sh
: ${FENMARK_TEST_DIR:?set FENMARK_TEST_DIR to the absolute test folder}
export FENMARK_TEST_DIR
FT=$FENMARK_TEST_DIR; HERE=${${(%):-%x}:A:h}; ax=$FT/bin/ax; APP=${FENMARK_APP:-$FT/app/Fenmark.app}; DATA=${FENMARK_DATA:-$FT/data}; APPLOG=$FT/app.log
PW=${FENMARK_PW:-throwaway-Pass-1}   # invented password, only for test journals

# start [app] [data folder]: starts through LaunchServices, so macOS sees Fenmark (not the agent app) as the owner of privacy questions
start(){ local app=${1:-$APP} data=${2:-$DATA}
  pgrep -x mini-diarium >/dev/null && { echo "A Fenmark already runs. Ask the maintainer. Nothing started."; return 1; }
  [[ ${app:A} == ${FT:A}/* ]] || { echo "Put the app in $FT: the tools do not find or stop an app outside it."; return 1; }
  mkdir -p "$data"; : > "$APPLOG"
  open -n --env MINI_DIARIUM_APP_DIR="$data" --stdout "$APPLOG" --stderr "$APPLOG" "$app"
  for i in {1..20}; do sleep 0.4; $ax dump 2>/dev/null | grep -q WebArea && break; done; sleep .6
  grep -qF "app dir override: $data" "$APPLOG" || { echo "NO OVERRIDE IN THE LOG: quit now"; quit; return 1; }; }
quit(){ local p; p=$($ax pid) || { echo "no test app"; return 1; }
  $ax mod 12 c; for i in {1..30}; do kill -0 $p 2>/dev/null || { echo quit; return; }; sleep .3; done; echo "STILL RUNNING $p"; return 1; }
unlock(){ $ax type "Enter your password" "${1:-$PW}" press "Unlock Journal" wait "Lock journal" 10; }
lock(){ $ax press "Lock journal" wait "Back to Journals" 8; }
tolist(){ $ax press "Back to Journals" sleep .6; }
sel(){ $ax after "Rename $1" Open sleep .6; }            # sel <journal name>: from the list to the unlock screen
menu(){ $ax press "More options" sleep .3 press "$1" sleep .5; }
prefs(){ menu Preferences; $ax sleep .3 press "$1" sleep .8; }
esc(){ $ax key 53 sleep .4; }
tour(){ $ax sleep .8; for i in 1 2 3 4 5; do $ax dump | grep -q 'Minimize tour' || break; $ax dump | grep -qE '^Button \| Done' && { $ax press Done; break; }; $ax press Next sleep .3; done; }
# mk <folder> <file name> <journal name>: from the journal list
mk(){ $ax press "Create New Journal" path "$1" setname "$2" press Save wait "e.g. My Journal" 5 replace "e.g. My Journal" "$3" press Add wait "Repeat Password" 6 type "Enter your password" "$PW" type "Repeat your password" "$PW" press "Create Journal" wait "Lock journal" 15; tour; }
# pick <pop-up label> <start of the value>: the native menu blocks the press call, so that call runs in the background
pick(){ ($ax press "$1" >/dev/null &); sleep .8
  osascript - "$($ax pid)" "$2" <<'O'
on run argv
tell application "System Events"
 if (unix id of (first process whose frontmost is true)) is not ((item 1 of argv) as integer) then error "test app not in front"
 keystroke (item 2 of argv)
 delay 0.4
 key code 36
end tell
end run
O
  sleep .6; $ax dump | grep "PopUpButton | $1"; }
openf(){ $ax path "$1" press Open sleep ${2:-1.5}; }     # in a native open dialog
impo(){ menu Import; pick Format "$1"; $ax press Browse; openf "$2" .6; $ax press "Start Import"; }   # impo <format> <file>
count(){ menu Statistics; $ax dump | grep -A1 'Total Entries' | tail -1; esc; }
shot(){ local w; w=$($FT/bin/windows app 2>/dev/null | head -1 | cut -d' ' -f1); [[ -n $w ]] && screencapture -x -o -l$w "$1"; }   # shot <file.png>
dialogs(){ $FT/bin/windows dialogs; }
