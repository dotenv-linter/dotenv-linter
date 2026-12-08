#!/usr/bin/env bash

set -euo pipefail

usage() {
    echo "Usage: ./release.sh v4.1.0"
}

if [ -z "${1:-}" ]; then
    echo "Please provide a tag..."
    usage
    exit 1
fi

tag="$1"
if ! [[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "Invalid tag '$tag': tag must be 'v' followed by a valid semantic version, like 'v4.1.0'"
    exit 1
fi

# Untracked files (local .env, notes, ...) are fine, modified tracked files are not.
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    echo "The working tree is not clean. Commit or stash your changes first."
    exit 1
fi

if ! command -v git-cliff > /dev/null 2>&1; then
    echo "'git-cliff' is required: https://git-cliff.org/docs/installation"
    exit 1
fi

version="${tag#v}"
branch_name="release-${version//./}"

git switch -c "$branch_name"

msg="# managed by release.sh"
cargo_toml="dotenv-cli/Cargo.toml"
tmp_file="$(mktemp)"
trap 'rm -f "$tmp_file"' EXIT

# Portable replacement for `sed -i`, which takes different arguments in GNU and
# BSD sed, so the script works on both Linux and macOS.
sed "s|^version = .* ${msg}\$|version = \"${version}\" ${msg}|" "$cargo_toml" > "$tmp_file"
mv "$tmp_file" "$cargo_toml"

if ! grep -q "^version = \"${version}\" ${msg}\$" "$cargo_toml"; then
    echo "Failed to update the version in ${cargo_toml}"
    exit 1
fi

# Update the changelog
git-cliff --tag "$tag" --unreleased --prepend CHANGELOG.md

# Update Cargo.lock with the new version
cargo check --workspace

# Commit changes
git add CHANGELOG.md "$cargo_toml" Cargo.lock
git commit -m "chore(release): $tag"

echo "Done."
echo "Now push the commit to GitHub."
echo "And after review, create a tag and push it to GitHub."
