#!/bin/zsh
# disk.sh exfat <image.sparseimage> <mount folder> [size=1g]   creates (if necessary) and attaches an exFAT image
# disk.sh dmg <file.dmg> <mount folder>                        attaches a release DMG read-only and accepts its licence text
# disk.sh eject <mount folder>
set -e
case ${1:-} in
 exfat) mkdir -p "$3"; [[ -e $2 ]] || hdiutil create -quiet -type SPARSE -size ${4:-1g} -fs ExFAT -volname FENTEST "$2"; hdiutil attach -quiet -nobrowse -mountpoint "$3" "$2";;
 dmg) mkdir -p "$3"; yes | PAGER=cat hdiutil attach -readonly -nobrowse -mountpoint "$3" "$2" >/dev/null 2>&1 || true; [[ -d "$3/Fenmark.app" ]] || { echo "not attached"; exit 1; };;
 eject) hdiutil detach "$2";;
 *) sed -n 2,4p "$0"; exit 9;;
esac
