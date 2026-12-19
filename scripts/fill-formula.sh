#!/usr/bin/env bash
# Usage: fill-formula.sh VERSION DIST_DIR FORMULA > filled.rb
# Fills version and the arm64 macOS sha256 from DIST_DIR's checksum; refuses a placeholder.
set -euo pipefail

version=$1
dist=$2
formula=$3

file="$dist/dstreamy-$version-aarch64-apple-darwin.tar.gz.sha256"
sum=$(cut -d' ' -f1 "$file")
[[ $sum =~ ^[0-9a-f]{64}$ ]] || { echo "$file holds no sha256" >&2; exit 1; }

filled=$(sed -E -e "s/^  version \"[^\"]*\"/  version \"$version\"/" -e "s/^  sha256 \"[^\"]*\"/  sha256 \"$sum\"/" "$formula")
grep -Fq "version \"$version\"" <<<"$filled" || { echo "version line not filled" >&2; exit 1; }
grep -Fq "sha256 \"$sum\"" <<<"$filled" || { echo "sha256 not filled" >&2; exit 1; }
printf '%s\n' "$filled"
