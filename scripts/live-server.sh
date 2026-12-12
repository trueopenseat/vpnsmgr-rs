#!/usr/bin/env bash
# Builds and starts an upstream SoftEther VPN Server for live tests.
#   scripts/live-server.sh <work dir> <admin password> [port]
# Prints nothing on success; the server listens on 127.0.0.1:<port> (default 5555),
# and only there.
# vpncmd uses 5555, a default listener that needs no root, unlike 443.
set -euo pipefail
WORK=${1:?work dir}; PW=${2:?password}; PORT=${3:-5555}
COMMIT=${SOFTETHER_COMMIT:-b930bfa4cde79b63e582694a89aa0f33d0e2c2a4}
SUDO=""; [ "$(id -u)" -ne 0 ] && SUDO="sudo"
mkdir -p "$WORK"; cd "$WORK"
if [ ! -x build/vpnserver ]; then
  $SUDO apt-get install -y --no-install-recommends cmake gcc g++ make pkgconf \
    libncurses-dev libreadline-dev libsodium-dev libssl-dev zlib1g-dev git >/dev/null
  if [ ! -d SoftEtherVPN ]; then
    git clone -q https://github.com/SoftEtherVPN/SoftEtherVPN.git
  fi
  cd SoftEtherVPN
  git fetch -q --depth 1 origin "$COMMIT" 2>/dev/null || true
  git checkout -q "$COMMIT" 2>/dev/null || true
  git submodule update -q --init --recursive
  CMAKE_FLAGS="-DCMAKE_BUILD_TYPE=Release" ./configure >/dev/null
  make -s -C build -j"$(nproc)" >/dev/null
  cd ..
  rm -rf build && cp -r SoftEtherVPN/build build
fi
cd build
./vpnserver stop >/dev/null 2>&1 || true
./vpnserver start >/dev/null
for _ in $(seq 1 30); do
  ./vpncmd localhost:5555 /SERVER /CMD About >/dev/null 2>&1 && break; sleep 1
done
./vpncmd localhost:5555 /SERVER /CMD ServerPasswordSet "$PW" >/dev/null 2>&1 || \
  ./vpncmd localhost:5555 /SERVER /PASSWORD:"$PW" /CMD About >/dev/null
./vpncmd localhost:5555 /SERVER /PASSWORD:"$PW" /CMD ListenerCreate "$PORT" >/dev/null 2>&1 || true
# On another port, close the default 5555: an Android emulator's adb
# probes 5555 and would talk to the VPN server instead.
if [ "$PORT" != 5555 ]; then
  ./vpncmd localhost:"$PORT" /SERVER /PASSWORD:"$PW" /CMD ListenerDelete 5555 >/dev/null
fi
