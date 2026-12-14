#!/usr/bin/env bash
set -euo pipefail

if (($# != 1)); then
    printf 'Usage: scripts/package-release.sh <tag>\n' >&2
    exit 2
fi

tag=$1
script_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
project_dir=$(cd -- "$script_dir/.." && pwd)
cd "$project_dir"

archive="knave-settings-${tag}-linux-x86_64.tar.gz"
stage="dist/knave-settings-${tag}-linux-x86_64"

rm -rf dist "$archive" SHA256SUMS.txt
mkdir -p "$stage/data/icons"

target_dir=${CARGO_TARGET_DIR:-target}
cp "$target_dir/release/knave-settings" "$stage/knave-settings"
chmod 755 "$stage/knave-settings"
cp data/de.knave.Settings.desktop "$stage/data/de.knave.Settings.desktop"
cp data/icons/knave-settings.svg "$stage/data/icons/de.knave.Settings.svg"
cp scripts/install-release.sh "$stage/install.sh"
chmod 755 "$stage/install.sh"
cp LICENSE README.md "$stage/"

tar -C dist -czf "$archive" "knave-settings-${tag}-linux-x86_64"
sha256sum "$archive" > SHA256SUMS.txt
printf 'Packaged %s and SHA256SUMS.txt\n' "$archive"
