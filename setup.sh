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
mkdir -p target
build_dir=$(mktemp -d "$PWD/target/tools-build-XXXXXXXX")
trap 'cargo clean --manifest-path desktop/Cargo.toml --target-dir "$build_dir"' EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
cargo install --path desktop --locked --force --root target/native-tools --target-dir "$build_dir"
cargo clean --manifest-path desktop/Cargo.toml --target-dir "$build_dir"
trap - EXIT INT TERM
printf 'Setup complete. Run sh launch.sh to start Tools.\n'
