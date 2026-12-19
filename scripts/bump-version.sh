#!/usr/bin/env bash
# Syncs the project version into Cargo.toml and Cargo.lock.
# Invoked by semantic-release (@semantic-release/exec prepareCmd) with the next
# release version, so the compiled binary reports the published version.
set -euo pipefail

version="${1:?usage: bump-version.sh <version>}"

# Update the [package] version in Cargo.toml.
# Only the package version line starts with 'version = "'; dependency versions
# live inside inline tables (e.g. `tokio = { version = "1" }`), so they are safe.
sed -i -E "s/^version = \".*\"/version = \"${version}\"/" Cargo.toml

# Update the cloudflare-ddns entry in Cargo.lock so `cargo build --locked` stays
# valid (the Dockerfile builds with --locked).
awk -v v="$version" '
  /^name = "cloudflare-ddns"$/ {
    print
    getline
    sub(/^version = ".*"/, "version = \"" v "\"")
    print
    next
  }
  { print }
' Cargo.lock > Cargo.lock.tmp && mv Cargo.lock.tmp Cargo.lock

echo "Bumped Cargo.toml and Cargo.lock to ${version}"
