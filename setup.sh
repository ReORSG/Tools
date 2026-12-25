#!/bin/sh
set -eu
cd "$(dirname "$0")"

for tool in git cargo; do
    if ! command -v "$tool" >/dev/null 2>&1; then
        printf '%s is missing. See the native setup section in README.md.\n' "$tool" >&2
        exit 1
    fi
done

git submodule update --init -- SceneLogic GameLogic
cargo build --release --locked --manifest-path desktop/Cargo.toml
printf 'Setup complete. Run sh launch.sh to start Tools.\n'
