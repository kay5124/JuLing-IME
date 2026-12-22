#!/bin/bash
set -euo pipefail
scripts=$(cd "$(dirname "$0")" && pwd -P)
exec swift "$scripts/signature.swift" "$@"
