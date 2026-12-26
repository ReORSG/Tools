#!/bin/sh
cd "$(dirname "$0")" || exit 1
platform=$(uname -s | tr '[:upper:]' '[:lower:]')
architecture=$(uname -m | tr '[:upper:]' '[:lower:]')
bundled="native/$platform-$architecture/tools-desktop"
if [ -x "$bundled" ]; then
    exec "$bundled" "$@"
fi
installed="target/native-tools/bin/tools-desktop"
if [ -x "$installed" ]; then
    exec "$installed" "$@"
fi
printf '%s\n' 'Native Tools is not installed. Run sh setup.sh first.' >&2
exit 1
