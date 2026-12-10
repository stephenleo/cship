---
name: setup
description: Install the cship binary if it is missing and set cship as the Claude Code statusline. Never replaces an existing statusLine; asks the user to run the installer themselves.
disable-model-invocation: true
---

# cship setup

Set up [cship](https://cship.dev) as the Claude Code statusline. Work through the steps in order and report what each one did.

Rules that apply to every step:

- Never replace or edit an existing `statusLine` value. If one is set, report it and leave it.
- Never run an installer yourself. The user runs it (step 3).
- Use the commands for the user's OS: the `sh` blocks on macOS and Linux, the PowerShell blocks on Windows.

## 1. Find the settings file

Claude Code reads `settings.json` from `CLAUDE_CONFIG_DIR` when it is set, and from `~/.claude` otherwise.

```sh
echo "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json"
```

```powershell
$dir = if ($env:CLAUDE_CONFIG_DIR) { $env:CLAUDE_CONFIG_DIR } else { Join-Path $env:USERPROFILE '.claude' }
Join-Path $dir 'settings.json'
```

Call this path SETTINGS below.

## 2. Check whether cship is installed

```sh
command -v cship || ls "$HOME/.local/bin/cship"
```

```powershell
(Get-Command cship -ErrorAction SilentlyContinue).Source; Test-Path "$env:USERPROFILE\.local\bin\cship.exe"
```

If cship is found, note its path and go to step 4.

## 3. Ask the user to run the installer

Do not run the installer yourself: it reads from the terminal and can prompt for optional extras, which can hang a tool call or let a stray keypress approve `sudo`. Tell the user that cship is not installed and what the official installer does:

- downloads the cship binary to `~/.local/bin` (`%USERPROFILE%\.local\bin` on Windows) and creates `~/.config/cship.toml` if it does not exist;
- offers to install Starship when it is missing (`curl -sS https://starship.rs/install.sh | sh` on macOS and Linux, winget on Windows) and, on Linux, `libsecret-tools` (`sudo apt-get install -y libsecret-tools`); both are optional and can be declined;
- adds the cship `statusLine` to `~/.claude/settings.json` (the default location, even when `CLAUDE_CONFIG_DIR` is set) only when that file already exists (the Windows installer also creates it when `~/.claude` exists), keeps an existing `statusLine`, and sets up Codex as well if it finds Codex;
- the scripts are at https://cship.dev/install.sh and https://cship.dev/install.ps1 for review.

Ask them to run the one-line command for their OS in their own terminal, or in this session with Claude Code's `!` prefix (for example `! curl -fsSL https://cship.dev/install.sh | bash`), and to tell you when it has finished. Then stop and wait. If they would rather not install, point them to https://cship.dev for the manual steps and stop.

macOS / Linux:

```sh
curl -fsSL https://cship.dev/install.sh | bash
```

Windows (PowerShell):

```powershell
irm https://cship.dev/install.ps1 | iex
```

Once the user confirms it finished, check step 2 again. If `cship` is still not on PATH, use the full path `~/.local/bin/cship` (`%USERPROFILE%\.local\bin\cship.exe`) in the next steps, and tell the user to add that folder to PATH (the installer prints the exact line). Do not edit shell profiles yourself.

## 4. Add the statusLine only when none is set

Set CMD to `cship` when `cship` is on PATH, otherwise to the full path of the binary. The commands below make no change when SETTINGS already has a `statusLine`, and stop without writing when SETTINGS is not valid JSON.

macOS / Linux:

```sh
python3 - "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json" "cship" <<'PY'
import json, os, sys
path, cmd = sys.argv[1], sys.argv[2]
data = {}
if os.path.exists(path):
    with open(path) as f:
        text = f.read()
    if text.strip():
        data = json.loads(text)
if not isinstance(data, dict):
    sys.exit(f"{path} is not a JSON object; left unchanged")
if "statusLine" in data:
    print(f"statusLine already set in {path}; left unchanged: {json.dumps(data['statusLine'])}")
    sys.exit(0)
data["statusLine"] = {"type": "command", "command": cmd}
os.makedirs(os.path.dirname(path), exist_ok=True)
with open(path, "w") as f:
    json.dump(data, f, indent=2)
    f.write("\n")
print(f"statusLine added to {path}")
PY
```

Replace the second argument `"cship"` with CMD when it differs. Without `python3`, read SETTINGS and add the key with the Edit tool, under the same rules.

Windows:

```powershell
$ErrorActionPreference = 'Stop'
$cmd = 'cship'
$dir = if ($env:CLAUDE_CONFIG_DIR) { $env:CLAUDE_CONFIG_DIR } else { Join-Path $env:USERPROFILE '.claude' }
$settings = Join-Path $dir 'settings.json'
$raw = if (Test-Path $settings) { Get-Content $settings -Raw } else { '' }
$json = if ($raw -and $raw.Trim()) { $raw | ConvertFrom-Json } else { [PSCustomObject]@{} }
if ($json.PSObject.Properties['statusLine']) {
  "statusLine already set in ${settings}; left unchanged: $($json.statusLine | ConvertTo-Json -Compress)"
} else {
  $json | Add-Member -NotePropertyName statusLine -NotePropertyValue ([PSCustomObject]@{ type = 'command'; command = $cmd })
  New-Item -ItemType Directory -Force -Path $dir | Out-Null
  [IO.File]::WriteAllText($settings, ($json | ConvertTo-Json -Depth 100), (New-Object Text.UTF8Encoding $false))
  "statusLine added to $settings"
}
```

If the existing `statusLine` runs something other than cship, tell the user it was kept and that they can switch by setting it to `{"type": "command", "command": "cship"}` themselves.

## 5. Confirm

```sh
cship explain
```

Use the full path from step 3 if `cship` is not on PATH. Summarise for the user: where cship is installed, whether `statusLine` was added or left as it was, and the config file `cship explain` reports. The statusline shows on the next update; if it does not, restart Claude Code. To customise it, edit `~/.config/cship.toml` (see https://cship.dev/configuration).
