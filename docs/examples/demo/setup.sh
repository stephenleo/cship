#!/usr/bin/env bash
# Builds the sandbox that docs/examples/demo.tape records in: a small Rust
# project on a git branch, the demo cship.toml, and three Claude Code session
# payloads (normal, warn, critical). Source it from the repo root:
#
#   source docs/examples/demo/setup.sh
#
# It puts target/release on PATH, points STARSHIP_CONFIG at the demo
# starship-demo.toml and leaves you in the sandbox project.

DEMO_SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DEMO_DIR="${CSHIP_DEMO_DIR:-/tmp/cship-demo}"
APP="$DEMO_DIR/myapp"

rm -rf "$DEMO_DIR"
mkdir -p "$APP/src"
printf '[package]\nname = "myapp"\nversion = "0.1.0"\nedition = "2021"\n' > "$APP/Cargo.toml"
printf 'fn main() {}\n' > "$APP/src/main.rs"
cp "$DEMO_SRC/cship.toml" "$APP/cship.toml"

now=$(date +%s)
# payload NAME COST CONTEXT_PCT FIVE_HOUR_PCT SEVEN_DAY_PCT
payload() {
  cat > "$APP/$1.json" <<JSON
{
  "session_id": "demo",
  "cwd": "$APP",
  "version": "2.1.0",
  "model": { "id": "claude-opus-4-5", "display_name": "Opus 4.5" },
  "workspace": { "current_dir": "$APP", "project_dir": "$APP" },
  "cost": { "total_cost_usd": $2, "total_lines_added": 156, "total_lines_removed": 23 },
  "context_window": { "context_window_size": 200000, "used_percentage": $3 },
  "effort": { "level": "high" },
  "rate_limits": {
    "five_hour": { "used_percentage": $4, "resets_at": $((now + 3 * 3600 + 1240)) },
    "seven_day": { "used_percentage": $5, "resets_at": $((now + 4 * 86400 + 7300)) }
  }
}
JSON
}
payload normal 1.42 18 21 34
payload warn 7.85 52 63 58
payload critical 18.30 86 91 83

git -C "$APP" init -q -b feat/statusline
git -C "$APP" add -A
git -C "$APP" -c user.name=demo -c user.email=demo@example.com commit -qm init

export STARSHIP_CONFIG="$DEMO_SRC/starship-demo.toml"
export PATH="${CSHIP_BIN_DIR:-$(cd "$DEMO_SRC/../../.." && pwd)/target/release}:$PATH"
cd "$APP" || return
