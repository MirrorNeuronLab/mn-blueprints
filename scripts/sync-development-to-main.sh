#!/usr/bin/env bash
# Promote public changes while preserving the production catalog policy.
set -euo pipefail
scripts=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
export PYTHONDONTWRITEBYTECODE=1
exec "${MN_BLUEPRINT_PYTHON:-python3}" "$scripts/promote_public_catalog.py" "$@"
