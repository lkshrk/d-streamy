#!/bin/bash
# Usage: check-arm64.sh FILE — fails unless FILE is a Mach-O holding exactly an arm64 slice.
set -euo pipefail
archs=$(lipo -archs "$1")
[ "$archs" = arm64 ] || { echo "$1 is not arm64-only (archs: $archs)" >&2; exit 1; }
