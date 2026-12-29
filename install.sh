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
# capture its output rather than passing a quiet flag. CLAUDE_CONFIG_DIR is unset
# for it because step 7a restores the statusLine only in ~/.claude.
if command -v cship >/dev/null 2>&1; then
  section "Clean up previous install"
  OLD_CSHIP=$(command -v cship)
  UNINSTALL_OUT=$(unset CLAUDE_CONFIG_DIR; cship uninstall 2>&1) || { rc=$?; printf '%s\n' "$UNINSTALL_OUT" >&2; exit "$rc"; }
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

# ── 6. cship.toml: write the starter config (idempotent) ──────────────────────
# The starter config is the `default` preset built into the binary. A release
# older than `cship preset` lacks the subcommand, so fall back to downloading
# the same file from main (CSHIP_PRESET_URL overrides it, for testing).
CSHIP_CONFIG="$ROOT/.config/cship.toml"
PRESET_URL="${CSHIP_PRESET_URL:-https://raw.githubusercontent.com/stephenleo/cship/main/presets/default.toml}"

# download_preset: fetch the default preset to $CSHIP_CONFIG, never replacing
# an existing file. Returns non-zero on any failure.
download_preset() {
  local tmp="$CSHIP_CONFIG.cship-tmp"
  mkdir -p "$(dirname "$CSHIP_CONFIG")" || return 1
  if curl -fsSL "$PRESET_URL" -o "$tmp" 2>/dev/null && [ -s "$tmp" ] && [ ! -e "$CSHIP_CONFIG" ]; then
    mv "$tmp" "$CSHIP_CONFIG"
  else
    rm -f "$tmp"
    return 1
  fi
}

section "Config"
if [ -f "$CSHIP_CONFIG" ]; then
  info "Kept existing $(tilde "$CSHIP_CONFIG")"
elif "$INSTALL_DIR/cship" preset default -o "$CSHIP_CONFIG" >/dev/null 2>&1; then
  ok "Created $(tilde "$CSHIP_CONFIG")"
elif download_preset; then
  ok "Created $(tilde "$CSHIP_CONFIG")"
else
  warn "Could not write $(tilde "$CSHIP_CONFIG"). Create it later with: cship preset default -o ~/.config/cship.toml"
fi

# ── 7. Detect coding agents and choose which to configure ────────────────────
# Claude Code: `claude` on PATH or ~/.claude exists.
# Codex: `codex` on PATH at MIN_CODEX or newer (custom status lines first
# shipped there), or ${CODEX_HOME:-~/.codex} exists when `codex` is not on PATH.
# Antigravity CLI: ~/.gemini/antigravity-cli exists (agy creates it on first run).
CODEX_DIR="${CODEX_HOME:-$ROOT/.codex}"
MIN_CODEX="0.171.0"
AGY_DIR="$ROOT/.gemini/antigravity-cli"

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
# select_agents NAME...: checkbox menu on /dev/tty for the agents found, all
# pre-checked. ↑/↓ or k/j move, space toggles, enter confirms (needs at least
# one checked). Sets PICKED to the checked names, one per line; returns 1 if
# stty is unusable.
select_agents() {
  local names=("$@") n=$# cur=0 drawn=false hint i mark key saved
  local -a on=()
  for ((i = 0; i < n; i++)); do on[i]=1; done
  saved=$(stty -g </dev/tty 2>/dev/null) || return 1
  stty -icanon -echo min 1 time 0 </dev/tty 2>/dev/null || return 1
  trap 'stty "$saved" </dev/tty; printf "\033[?25h" >/dev/tty; exit 130' INT TERM
  hint="${DIM}↑/↓ move · space toggle · enter confirm${RESET}"
  printf '\n  %s? Configure cship for:%s\n\033[?25l' "$BOLD" "$RESET" >/dev/tty
  while :; do
    [ "$drawn" = true ] && printf '\033[%dA' $((n + 1)) >/dev/tty
    drawn=true
    for ((i = 0; i < n; i++)); do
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
                 '[A') cur=$(( (cur + n - 1) % n )) ;;
                 '[B') cur=$(( (cur + 1) % n )) ;;
               esac ;;
      k) cur=$(( (cur + n - 1) % n )) ;;
      j) cur=$(( (cur + 1) % n )) ;;
      ' ') on[$cur]=$(( 1 - on[cur] )) ;;
      '')  case " ${on[*]} " in *" 1 "*) break ;; esac
           hint="${YELLOW}Select at least one agent (space toggles)${RESET}" ;;
    esac
  done
  stty "$saved" </dev/tty
  trap - INT TERM
  # Collapse the menu (blank, question, items, hint) to one summary line.
  printf '\033[%dA\033[J\033[?25h' $((n + 3)) >/dev/tty
  PICKED=""
  for ((i = 0; i < n; i++)); do
    [ "${on[$i]}" = 1 ] && PICKED="${PICKED}${names[$i]}"$'\n'
  done
  local shown=${PICKED%$'\n'}
  ok "Configure cship for: ${shown//$'\n'/, }"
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

HAS_AGY=false
[ -d "$AGY_DIR" ] && HAS_AGY=true

SETUP_CLAUDE=$HAS_CLAUDE
SETUP_CODEX=$HAS_CODEX
SETUP_AGY=$HAS_AGY
FOUND=()
[ "$HAS_CLAUDE" = "true" ] && FOUND+=("Claude Code")
[ "$HAS_CODEX" = "true" ] && FOUND+=("Codex")
[ "$HAS_AGY" = "true" ] && FOUND+=("Antigravity CLI")
if [ ${#FOUND[@]} -eq 0 ]; then
  warn "No Claude Code, Codex or Antigravity CLI installation found. To wire cship up later:"
  info "Claude Code: add \"statusLine\": {\"type\": \"command\", \"command\": \"cship\"} to ~/.claude/settings.json"
  info "Codex ($MIN_CODEX+): run 'cship codex-setup'"
  info "Antigravity CLI: add the same statusLine to ~/.gemini/antigravity-cli/settings.json"
else
  FOUND_TEXT=$(printf '%s\n' "${FOUND[@]}")
  if [ ${#FOUND[@]} -eq 1 ]; then
    ok "Found ${FOUND[0]}"
  else
    # "A and B", or "A, B and C".
    LAST=${FOUND_TEXT##*$'\n'}
    REST=${FOUND_TEXT%$'\n'*}
    ok "Found ${REST//$'\n'/, } and $LAST"
  fi
  if [ ${#FOUND[@]} -gt 1 ] && [ "$YES" != "true" ] && [ "$INTERACTIVE" = "true" ]; then
    # No usable terminal (stty fails): keep the default of every agent found.
    if select_agents "${FOUND[@]}"; then
      case "$PICKED" in *"Claude Code"*) SETUP_CLAUDE=true ;; *) SETUP_CLAUDE=false ;; esac
      case "$PICKED" in *"Codex"*) SETUP_CODEX=true ;; *) SETUP_CODEX=false ;; esac
      case "$PICKED" in *"Antigravity CLI"*) SETUP_AGY=true ;; *) SETUP_AGY=false ;; esac
    fi
  fi
fi

# add_statusline LABEL FILE CREATE: add the cship statusLine to the JSON settings
# FILE (via python3), leaving one that is already set. With CREATE=true a missing
# FILE is created; otherwise it is skipped.
add_statusline() {
  local label=$1 file=$2 create=$3 result
  if ! command -v python3 >/dev/null 2>&1; then
    warn "$label: python3 not found, so settings.json was not updated."
    info "Add \"statusLine\": {\"type\": \"command\", \"command\": \"cship\"} to $(tilde "$file")"
    return
  fi
  if [ ! -f "$file" ] && [ "$create" != "true" ]; then
    info "$label: $(tilde "$file") not found — skipped ($label may not be installed yet)."
    return
  fi
  # The script prints one word (added / present) or an error message.
  if result=$(python3 - "$file" <<'PYEOF'
import json, os, sys
path = sys.argv[1]
d = {}
if os.path.exists(path):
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
    if [ "$result" = "added" ]; then
      ok "$label: statusLine added to $(tilde "$file")"
    else
      info "$label: statusLine already set in $(tilde "$file"), left as is"
    fi
  else
    warn "$label: could not update $(tilde "$file")${result:+ ($result)} — add statusLine manually."
  fi
}

# ── 7a. Claude Code: ~/.claude/settings.json — wire statusline ──────────────
if [ "$SETUP_CLAUDE" = "true" ]; then
  add_statusline "Claude Code" "$ROOT/.claude/settings.json" false
fi

# ── 7b. Codex: register cship as the status line provider in config.toml ─────
# `cship codex-setup` adds only settings that are not set yet, keeps comments
# and formatting, and backs up config.toml before changing it.
if [ "$SETUP_CODEX" = "true" ]; then
  # Indent its report under this section.
  "$INSTALL_DIR/cship" codex-setup --codex-home "$CODEX_DIR" | sed 's/^/  /' \
    || warn "Codex: could not update config. See https://cship.dev/codex for the manual steps."
fi

# ── 7c. Antigravity CLI: ~/.gemini/antigravity-cli/settings.json ─────────────
# agy reads the same statusLine command as Claude Code. The directory exists
# (checked above), so a missing settings.json is created.
if [ "$SETUP_AGY" = "true" ]; then
  add_statusline "Antigravity CLI" "$AGY_DIR/settings.json" true
fi

# ── 8. Summary ────────────────────────────────────────────────────────────────
CONFIGURED=""
[ "$SETUP_CLAUDE" = "true" ] && CONFIGURED="Claude Code"
[ "$SETUP_CODEX" = "true" ] && CONFIGURED="${CONFIGURED:+$CONFIGURED, }Codex"
[ "$SETUP_AGY" = "true" ] && CONFIGURED="${CONFIGURED:+$CONFIGURED, }Antigravity CLI"
section "${GREEN}Done${RESET}${BOLD} — $CSHIP_VERSION installed"
info "Configured: ${CONFIGURED:-nothing yet (see above)}"
info "Config:     $(tilde "$CSHIP_CONFIG")"
info "Docs:       https://cship.dev"
info "Check:      cship explain"
# "A and B", or "A, B and C".
case "$CONFIGURED" in
  *", "*) RESTART="${CONFIGURED%, *} and ${CONFIGURED##*, }" ;;
  *) RESTART=$CONFIGURED ;;
esac
[ -n "$CONFIGURED" ] && info "Next:       restart $RESTART to load the status line"
case ":$PATH:" in
  *":$INSTALL_DIR:"*) ;;
  *) warn "$(tilde "$INSTALL_DIR") is not on your PATH. Add: export PATH=\"\$HOME/.local/bin:\$PATH\"" ;;
esac
