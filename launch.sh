#!/bin/sh
cd "$(dirname "$0")" || exit 1
platform=$(uname -s | tr '[:upper:]' '[:lower:]')
architecture=$(uname -m | tr '[:upper:]' '[:lower:]')
bundled="native/$platform-$architecture/tools-desktop"
if [ -x "$bundled" ]; then
    exec "$bundled" "$@"
fi
exec cargo run --release --offline --locked --manifest-path desktop/Cargo.toml -- "$@"
