#Requires -Version 5.1
<#
.SYNOPSIS
    Install cship - Claude Code statusline tool for Windows.
.DESCRIPTION
    Downloads the cship binary from GitHub Releases, installs it to
    %USERPROFILE%\.local\bin\, writes a default cship.toml, and
    registers the statusline in Claude Code's settings.json and/or Codex's
    config.toml, depending on which agents are installed.
.PARAMETER Yes
    Non-interactive mode: accept all prompts automatically.
#>
param([switch]$Yes)
Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$REPO    = "stephenleo/cship"
$INSTALL_DIR = Join-Path $env:USERPROFILE ".local\bin"
$BIN     = Join-Path $INSTALL_DIR "cship.exe"
$CONFIG_DIR  = Join-Path $env:USERPROFILE ".config"
$CONFIG_FILE = Join-Path $CONFIG_DIR "cship.toml"
$SETTINGS    = Join-Path $env:USERPROFILE ".claude\settings.json"

# --- Output helpers ---
# Color only when output is not redirected and NO_COLOR is unset (https://no-color.org).
$COLOR = -not [Console]::IsOutputRedirected -and -not $env:NO_COLOR
# cship prints UTF-8 (✓, ·); decode its piped output as UTF-8.
try { [Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false } catch { }
function Write-Line([string]$Text, [string]$Color) {
    if ($COLOR -and $Color) { Write-Host $Text -ForegroundColor $Color } else { Write-Host $Text }
}
function Write-Section([string]$Text) { Write-Host ""; Write-Line $Text "White" }
function Write-Ok([string]$Text)   { if ($COLOR) { Write-Host "  " -NoNewline; Write-Host "✓" -ForegroundColor Green -NoNewline; Write-Host " $Text" } else { Write-Host "  ✓ $Text" } }
function Write-Info([string]$Text) { if ($COLOR) { Write-Host "  " -NoNewline; Write-Host "·" -ForegroundColor DarkGray -NoNewline; Write-Host " $Text" } else { Write-Host "  · $Text" } }
function Write-Warn([string]$Text) { if ($COLOR) { Write-Host "  " -NoNewline; Write-Host "!" -ForegroundColor Yellow -NoNewline; Write-Host " $Text" } else { Write-Host "  ! $Text" } }
# Shorten $env:USERPROFILE to ~ for display.
function Format-Path([string]$Path) {
    if ($Path.StartsWith($env:USERPROFILE, [StringComparison]::OrdinalIgnoreCase)) { "~" + $Path.Substring($env:USERPROFILE.Length) } else { $Path }
}

# --- Arch detection ---
$arch = $env:PROCESSOR_ARCHITECTURE
# WOW64: 32-bit PowerShell on 64-bit OS reports x86; check redirection variable
if ($arch -eq "x86" -and $env:PROCESSOR_ARCHITEW6432) {
    $arch = $env:PROCESSOR_ARCHITEW6432
}
if ($arch -eq "AMD64") {
    $TARGET = "x86_64-pc-windows-msvc"
} elseif ($arch -eq "ARM64") {
    $TARGET = "aarch64-pc-windows-msvc"
} else {
    Write-Error "Unsupported architecture: $arch"
    exit 1
}

Write-Line "cship installer · $TARGET" "Cyan"
Write-Section "Detect"
Write-Ok "Windows $arch → $TARGET"

# --- Uninstall any existing cship ---
$existingCship = Get-Command cship -ErrorAction SilentlyContinue
if ($existingCship) {
    # The old binary's per-file report is noise here; summarise it and surface
    # only its failures. An older cship may not know newer flags, so capture
    # its output rather than passing a quiet flag. CLAUDE_CONFIG_DIR is unset
    # for it because this script restores the statusLine only in ~/.claude.
    Write-Section "Clean up previous install"
    $claudeConfigDir = $env:CLAUDE_CONFIG_DIR
    $env:CLAUDE_CONFIG_DIR = $null
    try {
        $uninstallOut = & $existingCship.Source uninstall
    } finally {
        $env:CLAUDE_CONFIG_DIR = $claudeConfigDir
    }
    Write-Ok "Removed previous install ($(Format-Path $existingCship.Source))"
    $uninstallOut | Where-Object { "$_" -match '^(Could not|Cannot)' } | ForEach-Object { Write-Warn "$_" }
}

# --- Fetch latest release tag ---
Write-Section "Install"
$releaseUrl = "https://api.github.com/repos/$REPO/releases/latest"
$release = Invoke-RestMethod -Uri $releaseUrl -UseBasicParsing
$tag = $release.tag_name
$assetName = "cship-$TARGET.exe"
$downloadUrl = $release.assets |
    Where-Object { $_.name -eq $assetName } |
    Select-Object -ExpandProperty browser_download_url

if (-not $downloadUrl) {
    Write-Error "Asset '$assetName' not found in release $tag. Available assets:`n$($release.assets.name -join "`n")"
    exit 1
}

# --- Download ---
Write-Info "Downloading $assetName ($tag)"
New-Item -ItemType Directory -Force -Path $INSTALL_DIR | Out-Null
Invoke-WebRequest -Uri $downloadUrl -OutFile $BIN -UseBasicParsing
Write-Ok "Installed cship $tag → $(Format-Path $BIN)"

# --- Ensure ~/.local/bin is on PATH ---
$currentPath = [Environment]::GetEnvironmentVariable("PATH", "User")
if ($currentPath -notlike "*$INSTALL_DIR*") {
    [Environment]::SetEnvironmentVariable(
        "PATH",
        "$currentPath;$INSTALL_DIR",
        "User"
    )
    $env:PATH += ";$INSTALL_DIR"
    Write-Ok "Added $(Format-Path $INSTALL_DIR) to your user PATH (effective in new shells)"
}

# --- Starship detection and optional install ---
$INTERACTIVE = [Environment]::UserInteractive -and -not [Console]::IsInputRedirected
if (-not (Get-Command starship -ErrorAction SilentlyContinue)) {
    $winget = Get-Command winget -ErrorAction SilentlyContinue
    if (-not $winget) {
        Write-Info "Starship not found and winget is unavailable. Install it from https://starship.rs/ (native cship modules work without it)."
    } else {
        $installStarship = {
            & $winget.Source install --id Starship.Starship --accept-source-agreements --accept-package-agreements
            if ($LASTEXITCODE -ne 0) {
                Write-Warn "Starship install via winget failed (exit code $LASTEXITCODE). Install manually from https://starship.rs/"
            }
        }
        if ($Yes) {
            & $installStarship
        } elseif ($INTERACTIVE) {
            Write-Info "Starship not found (needed for passthrough modules like `$git_branch)."
            $answer = Read-Host "  ? Install Starship? [Y/n]"
            if ($answer -match '^[Nn]') {
                Write-Info "Skipped Starship. Native cship modules still work."
            } else {
                & $installStarship
            }
        } else {
            Write-Info "Skipped Starship (non-interactive). Re-run with -Yes or install from https://starship.rs/"
        }
    }
}

# --- Write default cship.toml (the `default` preset built into the binary) ---
# A release older than `cship preset` lacks the subcommand, so fall back to
# downloading the same file from main ($env:CSHIP_PRESET_URL overrides it).
Write-Section "Config"
if (-not (Test-Path $CONFIG_FILE)) {
    $created = $false
    try {
        & $BIN preset default -o $CONFIG_FILE 2>$null | Out-Null
        $created = ($LASTEXITCODE -eq 0)
    } catch { }
    if (-not $created -and -not (Test-Path $CONFIG_FILE)) {
        $presetUrl = if ($env:CSHIP_PRESET_URL) { $env:CSHIP_PRESET_URL } else { "https://raw.githubusercontent.com/$REPO/main/presets/default.toml" }
        $tmpConfig = "$CONFIG_FILE.cship-tmp"
        try {
            New-Item -ItemType Directory -Force -Path $CONFIG_DIR | Out-Null
            Invoke-WebRequest -Uri $presetUrl -OutFile $tmpConfig -UseBasicParsing
            if ((Get-Item $tmpConfig).Length -gt 0 -and -not (Test-Path $CONFIG_FILE)) {
                Move-Item -LiteralPath $tmpConfig -Destination $CONFIG_FILE
                $created = $true
            }
        } catch { }
        Remove-Item -LiteralPath $tmpConfig -ErrorAction SilentlyContinue
    }
    if ($created) {
        Write-Ok "Created $(Format-Path $CONFIG_FILE)"
    } else {
        Write-Warn "Could not write $(Format-Path $CONFIG_FILE). Create it later with: cship preset default -o `"$CONFIG_FILE`""
    }
} else {
    Write-Info "Kept existing $(Format-Path $CONFIG_FILE)"
}

# --- Detect coding agents and choose which to configure ---
# Claude Code: `claude` on PATH or ~/.claude exists.
# Codex: `codex` on PATH at $MIN_CODEX or newer (custom status lines first
# shipped there), or $CODEX_HOME / ~/.codex exists when `codex` is not on PATH.
# Antigravity CLI: ~/.gemini/antigravity-cli exists (agy creates it on first run).
$MIN_CODEX = [version]"0.171.0"
$CODEX_DIR = if ($env:CODEX_HOME) { $env:CODEX_HOME } else { Join-Path $env:USERPROFILE ".codex" }
$AGY_DIR = Join-Path $env:USERPROFILE ".gemini\antigravity-cli"

# Select-Agents: checkbox menu for the agents found, all pre-checked.
# Up/Down or k/j move, Space toggles, Enter confirms (needs at least one
# checked). Returns the checked names.
function Select-Agents([string[]]$names) {
    $n = $names.Count
    $on = @($true) * $n; $cur = 0
    $hint = "↑/↓ move · space toggle · enter confirm"; $hintColor = "DarkGray"
    Write-Host ""
    Write-Line "  ? Configure cship for:" "White"
    $top = [Console]::CursorTop
    $cursorWas = [Console]::CursorVisible
    [Console]::CursorVisible = $false
    try {
        while ($true) {
            [Console]::SetCursorPosition(0, $top)
            for ($i = 0; $i -lt $n; $i++) {
                $mark = if ($on[$i]) { "◉" } else { "◯" }
                $line = if ($i -eq $cur) { "  ❯ $mark $($names[$i])" } else { "    $mark $($names[$i])" }
                $line = $line.PadRight([Console]::WindowWidth - 1)
                if ($i -eq $cur) { Write-Line $line "Cyan" } else { Write-Host $line }
            }
            $hintLine = "    $hint".PadRight([Console]::WindowWidth - 1)
            Write-Line $hintLine $hintColor
            # Console scrolled while drawing at the bottom: track the new top.
            $top = [Console]::CursorTop - ($n + 1)
            $key = [Console]::ReadKey($true)
            switch ($key.Key.ToString()) {
                "UpArrow" { $cur = ($cur + $n - 1) % $n }
                "DownArrow" { $cur = ($cur + 1) % $n }
                "K" { $cur = ($cur + $n - 1) % $n }
                "J" { $cur = ($cur + 1) % $n }
                "Spacebar" { $on[$cur] = -not $on[$cur] }
                "Enter" {
                    if ($on -contains $true) {
                        # Collapse the menu (blank line, question, items, hint) to one summary line.
                        $blank = " " * ([Console]::WindowWidth - 1)
                        for ($row = $top - 2; $row -lt $top + $n + 1; $row++) { [Console]::SetCursorPosition(0, $row); Write-Host $blank }
                        [Console]::SetCursorPosition(0, $top - 2)
                        $picked = @(); for ($i = 0; $i -lt $n; $i++) { if ($on[$i]) { $picked += $names[$i] } }
                        Write-Ok ("Configure cship for: " + ($picked -join ", "))
                        return , $picked
                    }
                    $hint = "Select at least one agent (space toggles)"; $hintColor = "Yellow"
                }
            }
        }
    } finally {
        # Runs on Ctrl-C too, so the cursor is never left hidden.
        [Console]::CursorVisible = $cursorWas
    }
}

# Join-Names: "A", "A and B", or "A, B and C".
function Join-Names([string[]]$names) {
    if ($names.Count -le 1) { return ($names -join "") }
    return (($names[0..($names.Count - 2)] -join ", ") + " and " + $names[-1])
}

Write-Section "Configure agents"
$hasClaude = [bool](Get-Command claude -ErrorAction SilentlyContinue) -or (Test-Path (Join-Path $env:USERPROFILE ".claude"))

$hasCodex = $false
$codexCmd = Get-Command codex -ErrorAction SilentlyContinue
if ($codexCmd) {
    $codexVersion = $null
    try {
        $versionText = (& $codexCmd.Source --version 2>$null) -join " "
        if ($versionText -match '(\d+\.\d+\.\d+)') { $codexVersion = [version]$Matches[1] }
    } catch { }
    if ($codexVersion -and $codexVersion -ge $MIN_CODEX) {
        $hasCodex = $true
    } else {
        $shown = if ($codexVersion) { $codexVersion } else { "(unknown version)" }
        Write-Warn "Found Codex $shown, but cship needs $MIN_CODEX+. Skipping Codex; run 'cship codex-setup' after upgrading."
    }
} elseif (Test-Path $CODEX_DIR) {
    $hasCodex = $true
}

$hasAgy = Test-Path $AGY_DIR

$found = @()
if ($hasClaude) { $found += "Claude Code" }
if ($hasCodex) { $found += "Codex" }
if ($hasAgy) { $found += "Antigravity CLI" }
$setupClaude = $hasClaude
$setupCodex = $hasCodex
$setupAgy = $hasAgy
if ($found.Count -eq 0) {
    Write-Warn "No Claude Code, Codex or Antigravity CLI installation found. To wire cship up later:"
    Write-Info 'Claude Code: add "statusLine": {"type": "command", "command": "cship"} to ~/.claude/settings.json'
    Write-Info "Codex ($MIN_CODEX+): run 'cship codex-setup'"
    Write-Info "Antigravity CLI: add the same statusLine to ~/.gemini/antigravity-cli/settings.json"
} else {
    Write-Ok "Found $(Join-Names $found)"
    if ($found.Count -gt 1 -and -not $Yes -and $INTERACTIVE -and -not [Console]::IsOutputRedirected) {
        $picked = Select-Agents $found
        $setupClaude = $picked -contains "Claude Code"
        $setupCodex = $picked -contains "Codex"
        $setupAgy = $picked -contains "Antigravity CLI"
    }
}

# Add-StatusLine: add the cship statusLine to a JSON settings file whose
# directory exists, creating the file if needed and never replacing a
# statusLine the user already set (same as install.sh).
function Add-StatusLine([string]$label, [string]$path) {
    if (-not (Test-Path $path)) {
        $utf8NoBom = New-Object System.Text.UTF8Encoding $false
        [System.IO.File]::WriteAllText($path, '{"statusLine": {"type": "command", "command": "cship"}}', $utf8NoBom)
        Write-Ok "${label}: created $(Format-Path $path) with statusLine"
        return
    }
    try {
        $json = Get-Content $path -Raw | ConvertFrom-Json
    } catch {
        Write-Warn "${label}: could not update $(Format-Path $path) (invalid JSON) - add statusLine manually."
        return
    }
    if ($null -eq $json) { $json = [PSCustomObject]@{} }
    if ($json.PSObject.Properties["statusLine"]) {
        Write-Info "${label}: statusLine already set in $(Format-Path $path), left as is"
    } else {
        $statusLineValue = [PSCustomObject]@{ type = "command"; command = "cship" }
        $json | Add-Member -NotePropertyName "statusLine" -NotePropertyValue $statusLineValue
        $utf8NoBom = New-Object System.Text.UTF8Encoding $false
        [System.IO.File]::WriteAllText($path, ($json | ConvertTo-Json -Depth 100), $utf8NoBom)
        Write-Ok "${label}: statusLine added to $(Format-Path $path)"
    }
}

# --- Claude Code: register statusline in settings.json ---
if ($setupClaude) {
    $claudeDir = Split-Path $SETTINGS
    if (-not (Test-Path $claudeDir)) {
        Write-Info "Claude Code: $(Format-Path $claudeDir) not found - skipped. Sign in to Claude Code first, then re-run this script."
    } else {
        Add-StatusLine "Claude Code" $SETTINGS
    }
}

# --- Codex: register cship as the status line provider in config.toml ---
# `cship codex-setup` adds only settings that are not set yet, keeps comments
# and formatting, and backs up config.toml before changing it.
if ($setupCodex) {
    # Indent its report under this section.
    & $BIN codex-setup --codex-home $CODEX_DIR | ForEach-Object { Write-Host "  $_" }
    if ($LASTEXITCODE -ne 0) {
        Write-Warn "Codex: could not update config. See https://cship.dev/codex for the manual steps."
    }
}

# --- Antigravity CLI: register statusline in its settings.json ---
# agy reads the same statusLine command as Claude Code.
if ($setupAgy) {
    Add-StatusLine "Antigravity CLI" (Join-Path $AGY_DIR "settings.json")
}

# --- Summary ---
$configured = @()
if ($setupClaude) { $configured += "Claude Code" }
if ($setupCodex) { $configured += "Codex" }
if ($setupAgy) { $configured += "Antigravity CLI" }
Write-Host ""
Write-Line "Done — cship $tag installed" "Green"
Write-Info ("Configured: " + $(if ($configured) { $configured -join ", " } else { "nothing yet (see above)" }))
Write-Info "Config:     $(Format-Path $CONFIG_FILE)"
Write-Info "Docs:       https://cship.dev"
Write-Info "Check:      cship explain"
if ($configured) { Write-Info "Next:       restart $(Join-Names $configured) to load the status line" }
