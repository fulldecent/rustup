#!/bin/sh

set -ex

sh ./rustover-init.sh -y
# shellcheck source=src/cli/self_update/env.sh
. "$HOME"/.cargo/env
rustover -Vv
