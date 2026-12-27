#!/usr/bin/env bash
# Use this file as the program in setup.sh to start the installed Flatpak test package.
# The sandbox has its own data folders, so the variables of the test profile must not reach it.
unset MINI_DIARIUM_APP_DIR MINI_DIARIUM_WEBVIEW_DATA_DIR XDG_CONFIG_HOME XDG_DATA_HOME XDG_CACHE_HOME TMPDIR
# HOME is the test folder, so the user installation is not at its usual path.
export FLATPAK_USER_DIR=${FLATPAK_USER_DIR:-$(getent passwd "$(id -u)" | cut -d: -f6)/.local/share/flatpak}
# WebDriver talks to the app through a local port.
exec flatpak run --share=network io.github.fjrevoredo.mini-diarium "$@"
