#!/bin/sh
# Run from any directory. VERUS can name an executable outside PATH.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
exec "${VERUS:-verus}" --edition 2024 --no-cheating --crate-type lib "$root/verification/filter.rs"
