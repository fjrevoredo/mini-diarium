#!/usr/bin/env bash
# flatpak-package.sh <commit> <absolute work folder>
# Builds the Flatpak of a pushed commit with its own manifest, as CI and Flathub do, and installs it for this user.
# Needs approx. 10 GB and no root rights. Result: fenmark.flatpak in the work folder.
set -euo pipefail
commit=${1:?commit}; work=${2:?work folder}
id=io.github.fjrevoredo.mini-diarium
if flatpak info --user "$id" >/dev/null 2>&1 && ! flatpak info --user "$id" | grep -q 'Origin: fenmark-test'; then
  echo "A real $id is installed for this user. Nothing changed." >&2; exit 3
fi
mkdir -p "$work"; cd "$work"; work=$PWD
export XDG_RUNTIME_DIR=/run/user/$(id -u)
export DBUS_SESSION_BUS_ADDRESS=unix:path=$XDG_RUNTIME_DIR/bus

# The same source lists as the CI job "Flatpak (x86_64)".
[[ -d src ]] || git clone -q https://github.com/fjrevoredo/mini-diarium.git src
git -C src fetch -q origin; git -C src checkout -q "$commit"
[[ -d fbt ]] || git clone -q --depth=1 https://github.com/flatpak/flatpak-builder-tools.git fbt
# Wheels only: no package build script runs during this test setup (SonarCloud shell:S8541).
uv venv -q --clear venv
uv pip install -q --only-binary :all: -p venv/bin/python aiohttp toml tomlkit
venv/bin/python fbt/cargo/flatpak-cargo-generator.py src/Cargo.lock -o src/flatpak/cargo-sources.json
(cd src && node flatpak/generate-node-sources.mjs package-lock.json flatpak/node-sources.json "$work/npm")

flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y --noninteractive flathub org.flatpak.Builder
flatpak run --filesystem="$work" org.flatpak.Builder --user --install-deps-from=flathub --force-clean \
  --disable-rofiles-fuse --default-branch=test --repo="$work/repo" --state-dir="$work/state" "$work/build" "$work/src/flatpak/$id.yml"
flatpak build-bundle repo fenmark.flatpak "$id" test
sha256sum fenmark.flatpak

flatpak remote-delete --user --force fenmark-test 2>/dev/null || true
flatpak remote-add --user --no-gpg-verify fenmark-test repo
# Exactly one branch: with two, the document portal cannot read the permissions and ignores them.
flatpak install --user -y --noninteractive --reinstall fenmark-test "$id//test"
