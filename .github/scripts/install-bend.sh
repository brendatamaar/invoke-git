#!/usr/bin/env bash
set -euo pipefail

: "${BEND_VERSION:?BEND_VERSION must be set}"
: "${BEND_SHA256_LINUX_X64:?BEND_SHA256_LINUX_X64 must be set}"

name="bend-${BEND_VERSION}-linux-x64.tar.gz"
curl --proto '=https' --tlsv1.2 -fsSL -o "/tmp/${name}" \
  "https://github.com/bendlang/bend/releases/download/v${BEND_VERSION}/${name}"
echo "${BEND_SHA256_LINUX_X64}  /tmp/${name}" | sha256sum -c -
tar -xzf "/tmp/${name}" -C /tmp
mkdir -p ~/.bend/bin
mv /tmp/bend/bend2 /tmp/bend/guide ~/.bend/
mv /tmp/bend/bin/bend ~/.bend/bin/bend
if [ -n "${GITHUB_PATH:-}" ]; then
  echo "$HOME/.bend/bin" >> "$GITHUB_PATH"
fi
~/.bend/bin/bend version
