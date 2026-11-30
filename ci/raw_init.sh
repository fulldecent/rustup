#!/bin/sh

set -ex

sh ./rustup-init.sh -y
# shellcheck source=src/cli/self_update/env.sh
. "$HOME"/.cargo/env
rustup -Vv
