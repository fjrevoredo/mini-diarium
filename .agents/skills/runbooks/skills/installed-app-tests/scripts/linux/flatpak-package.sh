#!/usr/bin/env bash
# flatpak-package.sh <unpacked .deb folder> <work folder>
# Packs the program of a .deb as a Flatpak with the permissions of flatpak/*.yml and installs it for this user.
# This tests the sandbox with the shipped program code. It is not the build that Flathub makes.
set -euo pipefail
deb=$(realpath "${1:?unpacked .deb folder}"); work=${2:?work folder}; runtime=${TEST_RUNTIME:-50}
id=io.github.fjrevoredo.mini-diarium
if flatpak info --user "$id" >/dev/null 2>&1 && ! flatpak info --user "$id" | grep -q 'Origin: fenmark-test'; then
  echo "A real $id is installed for this user. Nothing changed." >&2; exit 3
fi
mkdir -p "$work"; cd "$work"; rm -rf build repo
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y --noninteractive flathub "org.gnome.Platform//$runtime"
flatpak build-init build "$id" org.gnome.Platform org.gnome.Platform "$runtime"
install -Dm755 "$deb/usr/bin/mini-diarium" build/files/bin/mini-diarium
# Keep these the same as finish-args in the manifest.
flatpak build-finish build --command=mini-diarium --socket=wayland --socket=fallback-x11 --share=ipc --device=dri
flatpak build-export repo build test
flatpak remote-delete --user --force fenmark-test 2>/dev/null || true
flatpak remote-add --user --no-gpg-verify fenmark-test repo
# Exactly one branch: with two, the document portal cannot read the permissions and ignores them.
flatpak install --user -y --noninteractive --reinstall fenmark-test "$id//test"
flatpak run --command=ldd "$id" /app/bin/mini-diarium | { ! grep 'not found'; }
