# Animated README / cship.dev hero demo.
#
# Regenerate from the repo root (needs vhs, ttyd, ffmpeg, starship and a
# Nerd Font named "JetBrainsMono Nerd Font Mono"):
#
#   cargo build --release && vhs docs/examples/demo.tape
#
# The hidden setup builds a sandbox project and three Claude Code session
# payloads, then pipes each one through cship so the context bar, cost and
# usage limits move from normal to warn to critical. The top row is Starship
# passthrough ($directory$git_branch$rust); the bottom row is native modules.

Output docs/examples/demo.gif

Require starship

Set Shell "bash"
Set FontFamily "JetBrainsMono Nerd Font Mono"
Set FontSize 20
Set Width 1120
Set Height 390
Set Padding 28
Set Framerate 24
Set TypingSpeed 45ms
Set Theme "Catppuccin Mocha"
Set WindowBar Colorful
Set BorderRadius 10

Hide
Type "export PS1='\[\e[1;32m\]>\[\e[0m\] ' && source docs/examples/demo/setup.sh && clear"
Enter
Sleep 1.5s
Show

Type "cship < normal.json"
Sleep 300ms
Enter
Sleep 2.5s

Type "cship < warn.json"
Sleep 300ms
Enter
Sleep 2.5s

Type "cship < critical.json"
Sleep 300ms
Enter
Sleep 4s
