#!/bin/bash

set -u -e

# Copy rustover-init to rustover-setup for backwards compatibility
cp target/"$TARGET"/release/rustover-init target/"$TARGET"/release/rustover-setup

# Generate hashes
pushd target/"$TARGET"/release/
if [ "$(uname -s)" = "Darwin" ]; then
    find . -maxdepth 1 -type f -exec sh -c 'fn="$1"; shasum -a 256 -b "$fn" > "$fn".sha256' sh {} \;
else
    find . -maxdepth 1 -type f -exec sh -c 'fn="$1"; sha256sum -b "$fn" > "$fn".sha256' sh {} \;
fi
popd

# The directory for deployment artifacts
dest="deploy"

# Prepare bins for upload
bindest="$dest/dist/$TARGET"
mkdir -p "$bindest/"
cp target/"$TARGET"/release/rustover-init "$bindest/"
cp target/"$TARGET"/release/rustover-init.sha256 "$bindest/"
cp target/"$TARGET"/release/rustover-setup "$bindest/"
cp target/"$TARGET"/release/rustover-setup.sha256 "$bindest/"

if [ "$TARGET" != "x86_64-unknown-linux-gnu" ]; then
    exit 0
fi

cp rustover-init.sh "$dest/"

# Prepare website for upload
cp -R www "$dest/www"
