#!/usr/bin/env bash
# System packages GPUI needs to build and run on Ubuntu (CI and this dev container).
set -euo pipefail
SUDO=""; [ "$(id -u)" = 0 ] || SUDO=sudo
$SUDO apt-get update -qq
DEBIAN_FRONTEND=noninteractive $SUDO apt-get install -y -qq \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev libx11-xcb-dev libxcb1-dev \
  libxcb-xkb-dev libfontconfig-dev libfreetype-dev libssl-dev libzstd-dev libasound2-dev \
  mesa-vulkan-drivers clang cmake pkg-config xvfb
