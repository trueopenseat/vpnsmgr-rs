#!/usr/bin/env bash
# Packages needed to build vpnsmgr (gpui) on Debian/Ubuntu.
set -euo pipefail
SUDO=""; [ "$(id -u)" -ne 0 ] && SUDO="sudo"
$SUDO apt-get update -y
$SUDO apt-get install -y --no-install-recommends \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
  libfontconfig1-dev libfreetype-dev libx11-xcb-dev libxcb1-dev \
  libssl-dev libdbus-1-dev pkg-config clang cmake
