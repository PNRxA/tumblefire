#!/usr/bin/env bash
# Usage: scripts/run-server.sh [--port 7777] [--bot-fill 4] ...
set -euo pipefail
cd "$(dirname "$0")/.."
exec cargo run -p tumblefire-server --bin tumblefire-server -- "$@"
