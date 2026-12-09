#!/usr/bin/env bash
set -euo pipefail

# ── 0. Output helpers ─────────────────────────────────────────────────────────
# Color only on a terminal and when NO_COLOR is unset (https://no-color.org).
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
  BOLD=$'\033[1m' DIM=$'\033[2m' RED=$'\033[31m' GREEN=$'\033[32m' YELLOW=$'\033[33m' CYAN=$'\033[36m' RESET=$'\033[0m'
else
  BOLD='' DIM='' RED='' GREEN='' YELLOW='' CYAN='' RESET=''
fi
section() { printf '\n%s%s%s\n' "$BOLD" "$1" "$RESET"; }
ok()      { printf '  %s✓%s %s\n' "$GREEN" "$RESET" "$1"; }
info()    { printf '  %s·%s %s\n' "$DIM" "$RESET" "$1"; }
warn()    { printf '  %s!%s %s\n' "$YELLOW" "$RESET" "$1"; }
die()     { printf '%s✗ %s%s\n' "$RED" "$1" "$RESET" >&2; exit 1; }
# tilde PATH: print PATH with $HOME shortened to ~.
tilde()   { case "$1" in "$HOME"/*) printf '~%s' "${1#"$HOME"}" ;; *) printf '%s' "$1" ;; esac; }

# ── 0a. Argument parsing ──────────────────────────────────────────────────────
YES=false
for arg in "$@"; do
  case "$arg" in
    --yes|-y) YES=true ;;
    *) die "Unknown argument: $arg" ;;
  esac
done

# ── 0b. Interactive detection ─────────────────────────────────────────────────
# Non-interactive when /dev/tty is unavailable (Docker, CI pipelines, etc.)
INTERACTIVE=false
if { exec 3</dev/tty && exec 3<&-; } 2>/dev/null; then
  INTERACTIVE=true
fi

# Allow CSHIP_TEST_ROOT to override HOME for all path resolution (testability)
ROOT="${CSHIP_TEST_ROOT:-$HOME}"
INSTALL_DIR="$ROOT/.local/bin"

# ── 1. OS / Arch Detection ────────────────────────────────────────────────────
OS=$(uname -s)
ARCH=$(uname -m)

case "$OS" in
  Darwin)
    case "$ARCH" in
      arm64)  TARGET="aarch64-apple-darwin" ;;
      x86_64) TARGET="x86_64-apple-darwin" ;;
      *)      die "Unsupported macOS arch: $ARCH" ;;
    esac
    ;;
  Linux)
    case "$ARCH" in
      x86_64)  TARGET="x86_64-unknown-linux-musl" ;;
      aarch64) TARGET="aarch64-unknown-linux-musl" ;;
      *)       die "Unsupported Linux arch: $ARCH" ;;
    esac
    ;;
  *)
    die "Unsupported OS: $OS" ;;
esac

printf '%scship installer%s %s· %s%s\n' "$BOLD$CYAN" "$RESET" "$DIM" "$TARGET" "$RESET"
section "Detect"
ok "$OS $ARCH → $TARGET"

# ── 2. Uninstall any existing cship ───────────────────────────────────────────
# The old binary's per-file report is noise here; summarise it and surface only
# its failures ("Could not ..."). An older cship may not know newer flags, so
# capture its output rather than passing a quiet flag.
if command -v cship >/dev/null 2>&1; then
  section "Clean up previous install"
  OLD_CSHIP=$(command -v cship)
  UNINSTALL_OUT=$(cship uninstall 2>&1) || { rc=$?; printf '%s\n' "$UNINSTALL_OUT" >&2; exit "$rc"; }
  ok "Removed previous install ($(tilde "$OLD_CSHIP"))"
  printf '%s\n' "$UNINSTALL_OUT" | grep -E '^(Could not|Cannot)' | while IFS= read -r line; do warn "$line"; done || true
fi

# ── 3. Download Binary ────────────────────────────────────────────────────────
BINARY_URL="https://github.com/stephenleo/cship/releases/latest/download/cship-${TARGET}"
mkdir -p "$INSTALL_DIR"
section "Install"
info "Downloading cship-${TARGET} (latest release)"
curl -fsSL "$BINARY_URL" -o "${INSTALL_DIR}/cship"
chmod +x "${INSTALL_DIR}/cship"
if [ ! -s "${INSTALL_DIR}/cship" ]; then
  rm -f "${INSTALL_DIR}/cship"
  die "Downloaded binary is empty — check network or release URL"
fi
CSHIP_VERSION=$("${INSTALL_DIR}/cship" --version 2>/dev/null || echo cship)
ok "Installed $CSHIP_VERSION → $(tilde "${INSTALL_DIR}/cship")"

# ── 4. Linux: libsecret-tools check (optional keyring fallback) ───────────────
# cship reads the OAuth token from ~/.claude/.credentials.json; secret-tool is
# only consulted when that file is absent.
if [ "$OS" = "Linux" ] && ! command -v secret-tool >/dev/null 2>&1; then
  if [ "$YES" = "true" ]; then
    sudo apt-get install -y libsecret-tools
  elif [ "$INTERACTIVE" = "true" ]; then
    info "libsecret-tools is optional: a keyring fallback for usage limits when ~/.claude/.credentials.json is absent."
    printf "  %s?%s Install libsecret-tools? [Y/n] " "$CYAN" "$RESET"
    read -r answer </dev/tty
    case "$answer" in
      [Nn]*) info "Skipped libsecret-tools. Usage limits work once Claude Code has written ~/.claude/.credentials.json." ;;
      *)     sudo apt-get install -y libsecret-tools ;;
    esac
  else
    info "Skipped optional libsecret-tools (non-interactive). Re-run with --yes, or: sudo apt-get install -y libsecret-tools"
  fi
fi

# ── 5. Starship detection and optional install ────────────────────────────────
if ! command -v starship >/dev/null 2>&1; then
  if [ "$YES" = "true" ]; then
    curl -sS https://starship.rs/install.sh | sh -s -- --yes
  elif [ "$INTERACTIVE" = "true" ]; then
    info "Starship not found (needed for passthrough modules like \$git_branch)."
    printf "  %s?%s Install Starship? [Y/n] " "$CYAN" "$RESET"
    read -r answer </dev/tty
    case "$answer" in
      [Nn]*) info "Skipped Starship. Native cship modules still work." ;;
      *)     curl -sS https://starship.rs/install.sh | sh ;;
    esac
  else
    info "Skipped Starship (non-interactive). Re-run with --yes, or: curl -sS https://starship.rs/install.sh | sh"
  fi
fi

# ── 6. cship.toml — create minimal config (idempotent) ───────────────────────
CSHIP_CONFIG="$ROOT/.config/cship.toml"
mkdir -p "$(dirname "$CSHIP_CONFIG")"

CSHIP_BLOCK='# cship — Claude Code statusline
# Full config reference: https://cship.dev
[cship]
lines = [
  "$directory$git_branch$git_status$python$nodejs$rust",
  "$cship.model $cship.cost $cship.context_bar $cship.usage_limits"
]

[cship.model]
symbol = "🤖 "
style  = "bold cyan"

[cship.context_bar]
width              = 10
style              = "fg:#7dcfff"
warn_threshold     = 40.0
warn_style         = "fg:#e0af68"
critical_threshold = 70.0
critical_style     = "bold fg:#f7768e"

[cship.cost]
symbol             = "💰 "
style              = "fg:#a9b1d6"
warn_threshold     = 2.0
warn_style         = "fg:#e0af68"
critical_threshold = 5.0
critical_style     = "bold fg:#f7768e"

[cship.usage_limits]
five_hour_format   = "⌛ 5h {pct}% ({reset})"
seven_day_format   = "📅 7d {pct}% ({reset})"
separator          = " "
warn_threshold     = 60.0
warn_style         = "fg:#e0af68"
critical_threshold = 80.0
critical_style     = "bold fg:#f7768e"
'

section "Config"
if [ -f "$CSHIP_CONFIG" ]; then
  info "Kept existing $(tilde "$CSHIP_CONFIG")"
else
  printf '%s' "$CSHIP_BLOCK" > "$CSHIP_CONFIG"
  ok "Created $(tilde "$CSHIP_CONFIG")"
fi

# ── 7. Detect coding agents and choose which to configure ────────────────────
# Claude Code: `claude` on PATH or ~/.claude exists.
# Codex: `codex` on PATH at MIN_CODEX or newer (custom status lines first
# shipped there), or ${CODEX_HOME:-~/.codex} exists when `codex` is not on PATH.
CODEX_DIR="${CODEX_HOME:-$ROOT/.codex}"
MIN_CODEX="0.171.0"

# version_ge A B: true when dotted version A >= B (bash 3.2 compatible).
version_ge() {
  local IFS=.
  local -a a=($1) b=($2)
  local i x y
  for i in 0 1 2; do
    x=${a[$i]:-0}; y=${b[$i]:-0}
    if ((10#$x > 10#$y)); then return 0; fi
    if ((10#$x < 10#$y)); then return 1; fi
  done
  return 0
}

section "Configure agents"
# select_agents: checkbox menu on /dev/tty for Claude Code and Codex, both
# pre-checked. ↑/↓ or k/j move, space toggles, enter confirms (needs at least
# one checked). Sets SETUP_CLAUDE / SETUP_CODEX; returns 1 if stty is unusable.
select_agents() {
  local names=("Claude Code" "Codex") on=(1 1) cur=0 drawn=false hint i mark key saved
  saved=$(stty -g </dev/tty 2>/dev/null) || return 1
  stty -icanon -echo min 1 time 0 </dev/tty 2>/dev/null || return 1
  trap 'stty "$saved" </dev/tty; printf "\033[?25h" >/dev/tty; exit 130' INT TERM
  hint="${DIM}↑/↓ move · space toggle · enter confirm${RESET}"
  printf '\n  %s? Configure cship for:%s\n\033[?25l' "$BOLD" "$RESET" >/dev/tty
  while :; do
    [ "$drawn" = true ] && printf '\033[3A' >/dev/tty
    drawn=true
    for i in 0 1; do
      mark='◯'; [ "${on[$i]}" = 1 ] && mark='◉'
      if [ "$i" = "$cur" ]; then
        printf '\033[2K  %s❯ %s %s%s\n' "$CYAN$BOLD" "$mark" "${names[$i]}" "$RESET" >/dev/tty
      else
        printf '\033[2K    %s %s\n' "$mark" "${names[$i]}" >/dev/tty
      fi
    done
    printf '\033[2K    %s\n' "$hint" >/dev/tty
    # $(...) drops the newline, so enter reads as an empty string.
    key=$(dd bs=1 count=1 2>/dev/null </dev/tty)
    case "$key" in
      $'\033') case "$(dd bs=1 count=2 2>/dev/null </dev/tty)" in
                 '[A') cur=$(( (cur + 1) % 2 )) ;;  # two items: up == down
                 '[B') cur=$(( (cur + 1) % 2 )) ;;
               esac ;;
      k|j) cur=$(( (cur + 1) % 2 )) ;;
      ' ') on[$cur]=$(( 1 - on[cur] )) ;;
      '')  if [ "${on[0]}${on[1]}" != 00 ]; then break; fi
           hint="${YELLOW}Select at least one agent (space toggles)${RESET}" ;;
    esac
  done
  stty "$saved" </dev/tty
  trap - INT TERM
  # Collapse the menu (blank, question, items, hint) to one summary line.
  printf '\033[5A\033[J\033[?25h' >/dev/tty
  [ "${on[0]}" = 1 ] && SETUP_CLAUDE=true || SETUP_CLAUDE=false
  [ "${on[1]}" = 1 ] && SETUP_CODEX=true || SETUP_CODEX=false
  local picked=""
  [ "$SETUP_CLAUDE" = true ] && picked="Claude Code"
  [ "$SETUP_CODEX" = true ] && picked="${picked:+$picked, }Codex"
  ok "Configure cship for: $picked"
}

HAS_CLAUDE=false
if command -v claude >/dev/null 2>&1 || [ -d "$ROOT/.claude" ]; then
  HAS_CLAUDE=true
fi

HAS_CODEX=false
if command -v codex >/dev/null 2>&1; then
  CODEX_VERSION=$(codex --version 2>/dev/null | grep -Eo '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1 || true)
  if [ -n "$CODEX_VERSION" ] && version_ge "$CODEX_VERSION" "$MIN_CODEX"; then
    HAS_CODEX=true
  else
    warn "Found Codex ${CODEX_VERSION:-(unknown version)}, but cship needs $MIN_CODEX+. Skipping Codex; run 'cship codex-setup' after upgrading."
  fi
elif [ -d "$CODEX_DIR" ]; then
  HAS_CODEX=true
fi

SETUP_CLAUDE=$HAS_CLAUDE
SETUP_CODEX=$HAS_CODEX
if [ "$HAS_CLAUDE" = "true" ] && [ "$HAS_CODEX" = "true" ]; then
  ok "Found Claude Code and Codex"
  if [ "$YES" != "true" ] && [ "$INTERACTIVE" = "true" ]; then
    # No usable terminal (stty fails): keep the default of both.
    select_agents || true
  fi
elif [ "$HAS_CLAUDE" = "true" ]; then
  ok "Found Claude Code"
elif [ "$HAS_CODEX" = "true" ]; then
  ok "Found Codex"
else
  warn "No Claude Code or Codex installation found. To wire cship up later:"
  info "Claude Code: add \"statusLine\": {\"type\": \"command\", \"command\": \"cship\"} to ~/.claude/settings.json"
  info "Codex ($MIN_CODEX+): run 'cship codex-setup'"
fi

# ── 7a. Claude Code: ~/.claude/settings.json — wire statusline (via python3) ─
SETTINGS="$ROOT/.claude/settings.json"
if [ "$SETUP_CLAUDE" != "true" ]; then
  :
elif ! command -v python3 >/dev/null 2>&1; then
  warn "Claude Code: python3 not found, so settings.json was not updated."
  info "Add \"statusLine\": {\"type\": \"command\", \"command\": \"cship\"} to $(tilde "$SETTINGS")"
elif [ -f "$SETTINGS" ]; then
  # The script prints one word (added / present) or an error message.
  if CLAUDE_RESULT=$(python3 - "$SETTINGS" <<'PYEOF'
import json, sys
path = sys.argv[1]
try:
    with open(path) as f:
        d = json.load(f)
except (json.JSONDecodeError, ValueError) as e:
    print('invalid JSON: ' + str(e))
    sys.exit(1)
if 'statusLine' not in d:
    d['statusLine'] = {'type': 'command', 'command': 'cship'}
    with open(path, 'w') as f:
        json.dump(d, f, indent=2)
        f.write('\n')
    print('added')
else:
    print('present')
PYEOF
  ); then
    if [ "$CLAUDE_RESULT" = "added" ]; then
      ok "Claude Code: statusLine added to $(tilde "$SETTINGS")"
    else
      info "Claude Code: statusLine already set in $(tilde "$SETTINGS"), left as is"
    fi
  else
    warn "Claude Code: could not update $(tilde "$SETTINGS")${CLAUDE_RESULT:+ ($CLAUDE_RESULT)} — add statusLine manually."
  fi
else
  info "Claude Code: $(tilde "$SETTINGS") not found — skipped (Claude Code may not be installed yet)."
fi

# ── 7b. Codex: register cship as the status line provider in config.toml ─────
# `cship codex-setup` adds only settings that are not set yet, keeps comments
# and formatting, and backs up config.toml before changing it.
if [ "$SETUP_CODEX" = "true" ]; then
  # Indent its report under this section.
  "$INSTALL_DIR/cship" codex-setup --codex-home "$CODEX_DIR" | sed 's/^/  /' \
    || warn "Codex: could not update config. See https://cship.dev/codex for the manual steps."
fi

# ── 8. First-run preview ──────────────────────────────────────────────────────
section "Preview (cship explain)"
"$INSTALL_DIR/cship" explain || true

# ── 9. Summary ────────────────────────────────────────────────────────────────
CONFIGURED=""
[ "$SETUP_CLAUDE" = "true" ] && CONFIGURED="Claude Code"
[ "$SETUP_CODEX" = "true" ] && CONFIGURED="${CONFIGURED:+$CONFIGURED, }Codex"
section "${GREEN}Done${RESET}${BOLD} — $CSHIP_VERSION installed"
info "Configured: ${CONFIGURED:-nothing yet (see above)}"
info "Config:     $(tilde "$CSHIP_CONFIG")"
info "Docs:       https://cship.dev"
[ -n "$CONFIGURED" ] && info "Next:       restart ${CONFIGURED/, / and } to load the status line"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) warn "$(tilde "$INSTALL_DIR") is not on your PATH. Add: export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
esac
