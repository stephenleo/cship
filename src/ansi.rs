use nu_ansi_term::{Color, Style};

/// Apply a Starship-compatible style string to content using nu_ansi_term 0.50.
/// Style string format: space-separated tokens like "bold green" or "fg:red bg:blue".
/// Returns plain content string if style_str is None or empty.
pub fn apply_style(content: &str, style_str: Option<&str>) -> String {
    let Some(style_str) = style_str else {
        return content.to_string();
    };
    if style_str.trim().is_empty() {
        return content.to_string();
    }

    let mut style = Style::new();
    for token in style_str.split_whitespace() {
        match token.to_lowercase().as_str() {
            "bold" => style = style.bold(),
            "italic" => style = style.italic(),
            "underline" => style = style.underline(),
            "dimmed" => style = style.dimmed(),
            "blink" => style = style.blink(),
            "reverse" => style = style.reverse(),
            "hidden" => style = style.hidden(),
            "strikethrough" => style = style.strikethrough(),
            s => {
                let (is_bg, color_name) = if let Some(name) = s.strip_prefix("bg:") {
                    (true, name)
                } else if let Some(name) = s.strip_prefix("fg:") {
                    (false, name)
                } else {
                    (false, s)
                };
                if let Some(color) = parse_color(color_name) {
                    if is_bg {
                        style = style.on(color);
                    } else {
                        style = style.fg(color);
                    }
                }
            }
        }
    }

    style.paint(content).to_string()
}

/// Prefix `content` with an SGR reset, so a style opened before it (e.g. by a literal span
/// in a `format` string) doesn't carry into content that styles its own parts.
pub fn after_reset(content: &str) -> String {
    format!("\x1b[0m{content}")
}

/// Apply style with optional numeric threshold switching.
/// If `value` >= `critical_threshold` (both Some), applies `critical_style`.
/// If `value` >= `warn_threshold` (both Some), applies `warn_style`.
/// Otherwise applies base `style`. Falls back gracefully if thresholds are None.
///
/// [Source: architecture.md#Epic 1 Retrospective Addenda — ansi.rs Threshold Extension]
pub fn apply_style_with_threshold(
    content: &str,
    value: Option<f64>,
    style: Option<&str>,
    warn_threshold: Option<f64>,
    warn_style: Option<&str>,
    critical_threshold: Option<f64>,
    critical_style: Option<&str>,
) -> String {
    if let (Some(val), Some(thresh), Some(crit_style)) = (value, critical_threshold, critical_style)
        && val >= thresh
    {
        return apply_style(content, Some(crit_style));
    }
    if let (Some(val), Some(thresh), Some(w_style)) = (value, warn_threshold, warn_style)
        && val >= thresh
    {
        return apply_style(content, Some(w_style));
    }
    apply_style(content, style)
}

/// Resolve the effective style string based on numeric thresholds — without painting content.
/// Returns `critical_style` if `value` >= `critical_threshold` (both Some).
/// Returns `warn_style` if `value` >= `warn_threshold` (both Some).
/// Otherwise returns base `style`.
/// Used by modules that apply format strings but still need threshold-escalated style.
///
/// [Source: epics.md#Story 2.6]
pub fn resolve_threshold_style<'a>(
    value: Option<f64>,
    style: Option<&'a str>,
    warn_threshold: Option<f64>,
    warn_style: Option<&'a str>,
    critical_threshold: Option<f64>,
    critical_style: Option<&'a str>,
) -> Option<&'a str> {
    if let (Some(val), Some(thresh), Some(crit)) = (value, critical_threshold, critical_style)
        && val >= thresh
    {
        return Some(crit);
    }
    if let (Some(val), Some(thresh), Some(warn)) = (value, warn_threshold, warn_style)
        && val >= thresh
    {
        return Some(warn);
    }
    style
}

/// Remove terminal control characters from an untrusted string.
///
/// Fields in the Claude Code session JSON (directory names, model names, vim mode,
/// agent name, etc.) may contain attacker-influenced bytes — e.g. a malicious repo
/// can hold a directory whose name embeds raw ESC sequences. Emitting those verbatim
/// to the terminal enables escape-sequence injection (CWE-150): window-title spoofing,
/// cursor repositioning to overwrite on-screen text, or OSC 52 clipboard writes.
///
/// We drop every Unicode `Cc` (control) character, which covers ESC (0x1b), BEL (0x07),
/// backspace, CR/LF/TAB, and the C1 range (U+0080–U+009F). Styling escapes are added
/// later by [`apply_style`] from trusted config, so removing control bytes from the
/// raw value loses nothing legitimate while neutralizing injected sequences.
pub fn sanitize_control(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

/// Strip ANSI escape sequences from a string, returning plain text.
/// Used by `cship explain` to display module values in a readable table.
///
/// Removes CSI sequences (`ESC [ ... <letter>`) and OSC sequences
/// (`ESC ] ... BEL` or `ESC ] ... ESC \`), so the target of an OSC 8 hyperlink
/// is not counted as visible text.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                Some('[') => {
                    chars.next();
                    for c2 in chars.by_ref() {
                        if c2.is_ascii_alphabetic() {
                            break;
                        }
                    }
                }
                Some(']') => {
                    chars.next();
                    skip_osc_body(&mut chars);
                }
                _ => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Consume an OSC body up to and including its terminator (BEL or `ESC \`).
/// Any other ESC also ends the body but is left for the caller, since it starts
/// the next escape sequence. An unterminated sequence consumes the rest of the input.
fn skip_osc_body(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> String {
    let mut body = String::new();
    while let Some(&c) = chars.peek() {
        match c {
            '\x07' => {
                chars.next();
                break;
            }
            // Terminals end an OSC at any ESC. `ESC \` is the string terminator and
            // is consumed; any other ESC starts the next sequence and is left in place.
            '\x1b' => {
                let mut ahead = chars.clone();
                ahead.next();
                if ahead.peek() == Some(&'\\') {
                    chars.next();
                    chars.next();
                }
                break;
            }
            _ => {
                body.push(c);
                chars.next();
            }
        }
    }
    body
}

/// Clean a shell prompt printed by an external prompt tool (Oh My Posh) so it
/// can be embedded in a statusline as plain ANSI text.
///
/// - OSC sequences are removed (window title, working-directory and shell
///   integration marks such as OSC 0, 7, 9, 133 and 7777), except OSC 8
///   hyperlinks, which are kept with their terminator.
/// - Readline's `\x01` / `\x02` non-printing markers and carriage returns are removed.
///
/// SGR colour sequences and newlines are left as they are.
pub fn clean_prompt_output(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' if chars.peek() == Some(&']') => {
                chars.next();
                let body = skip_osc_body(&mut chars);
                if body == "8" || body.starts_with("8;") {
                    out.push_str("\x1b]");
                    out.push_str(&body);
                    out.push_str("\x1b\\");
                }
            }
            '\x01' | '\x02' | '\r' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Display width of `s` in terminal columns, ignoring ANSI escape sequences.
///
/// Strips ANSI first, then measures Unicode width (CJK and emoji count as 2,
/// combining marks as 0). Used to size `$fill` gaps. Note: Nerd Font glyphs live
/// in the Private Use Area, which `unicode-width` reports as width 1 even though
/// many terminals render them as 2 — so fill alignment can be off by a column
/// per glyph. This mirrors a known limitation in Starship.
pub fn display_width(s: &str) -> usize {
    use unicode_width::UnicodeWidthStr;
    strip_ansi(s).width()
}

fn parse_color(name: &str) -> Option<Color> {
    match name {
        "black" => Some(Color::Black),
        "red" => Some(Color::Red),
        "green" => Some(Color::Green),
        "yellow" => Some(Color::Yellow),
        "blue" => Some(Color::Blue),
        "purple" | "magenta" => Some(Color::Purple),
        "cyan" => Some(Color::Cyan),
        "white" => Some(Color::White),
        _ => {
            // #RRGGBB — 6-digit hex
            if name.starts_with('#') && name.len() == 7 {
                let r = u8::from_str_radix(&name[1..3], 16).ok()?;
                let g = u8::from_str_radix(&name[3..5], 16).ok()?;
                let b = u8::from_str_radix(&name[5..7], 16).ok()?;
                return Some(Color::Rgb(r, g, b));
            }
            // #RGB — 3-digit short-form (each nibble doubled)
            if name.starts_with('#') && name.len() == 4 {
                let mut chars = name[1..].chars();
                let r = hex_nibble(chars.next()?)? * 17;
                let g = hex_nibble(chars.next()?)? * 17;
                let b = hex_nibble(chars.next()?)? * 17;
                return Some(Color::Rgb(r, g, b));
            }
            // Numeric 256-color palette index (0–255)
            name.parse::<u8>().ok().map(Color::Fixed)
        }
    }
}

fn hex_nibble(c: char) -> Option<u8> {
    c.to_digit(16).map(|d| d as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_no_style_returns_plain_text() {
        assert_eq!(apply_style("Opus", None), "Opus");
    }

    #[test]
    fn test_display_width_ascii() {
        assert_eq!(display_width("abc"), 3);
        assert_eq!(display_width(""), 0);
    }

    #[test]
    fn test_display_width_emoji_is_two() {
        assert_eq!(display_width("💰"), 2);
    }

    #[test]
    fn test_display_width_ignores_ansi() {
        // Styled "x" still measures 1 column once ANSI is stripped.
        let styled = apply_style("x", Some("bold red"));
        assert!(styled.contains('\x1b'), "precondition: has ANSI");
        assert_eq!(display_width(&styled), 1);
    }

    #[test]
    fn test_empty_style_returns_plain_text() {
        assert_eq!(apply_style("Opus", Some("")), "Opus");
    }

    #[test]
    fn test_bold_green_style_contains_ansi_codes() {
        let result = apply_style("Opus", Some("bold green"));
        // Must contain an ANSI escape sequence
        assert!(
            result.contains('\x1b'),
            "expected ANSI escape in: {result:?}"
        );
        // Must contain the original content
        assert!(result.contains("Opus"), "expected 'Opus' in: {result:?}");
    }

    #[test]
    fn test_unknown_style_tokens_ignored_content_preserved() {
        // Unknown tokens are silently skipped; content is still output
        let result = apply_style("Opus", Some("nonexistent_color"));
        assert!(result.contains("Opus"));
    }

    #[test]
    fn test_fg_prefix_applies_foreground_color() {
        let result = apply_style("text", Some("fg:red"));
        assert!(result.contains('\x1b'), "expected ANSI in: {result:?}");
    }

    #[test]
    fn test_bg_prefix_applies_background_color() {
        let result = apply_style("text", Some("bg:blue"));
        assert!(result.contains('\x1b'), "expected ANSI in: {result:?}");
    }

    #[test]
    fn test_threshold_below_warn_uses_base_style() {
        // value 3.0 below warn 5.0 → base style (no ANSI when style is None)
        let result = apply_style_with_threshold(
            "$3.00",
            Some(3.0),
            None,
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert_eq!(result, "$3.00");
    }

    #[test]
    fn test_threshold_above_warn_uses_warn_style() {
        let result = apply_style_with_threshold(
            "$6.00",
            Some(6.0),
            None,
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert!(
            result.contains('\x1b'),
            "expected ANSI codes for warn: {result:?}"
        );
    }

    #[test]
    fn test_threshold_above_critical_uses_critical_style() {
        let result = apply_style_with_threshold(
            "$12.00",
            Some(12.0),
            None,
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("bold red"),
        );
        assert!(
            result.contains('\x1b'),
            "expected ANSI codes for critical: {result:?}"
        );
    }

    #[test]
    fn test_threshold_no_thresholds_uses_base() {
        let result =
            apply_style_with_threshold("text", Some(100.0), Some("green"), None, None, None, None);
        assert!(result.contains('\x1b'), "expected base style ANSI");
    }

    #[test]
    fn test_resolve_threshold_below_warn_returns_base() {
        let result = resolve_threshold_style(
            Some(3.0),
            Some("green"),
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert_eq!(result, Some("green"));
    }

    #[test]
    fn test_resolve_threshold_above_warn_returns_warn() {
        let result = resolve_threshold_style(
            Some(6.0),
            Some("green"),
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert_eq!(result, Some("yellow"));
    }

    #[test]
    fn test_resolve_threshold_above_critical_returns_critical() {
        let result = resolve_threshold_style(
            Some(12.0),
            Some("green"),
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert_eq!(result, Some("red"));
    }

    #[test]
    fn test_resolve_threshold_value_none_returns_base() {
        let result = resolve_threshold_style(
            None,
            Some("green"),
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert_eq!(result, Some("green"));
    }

    #[test]
    fn test_resolve_threshold_no_thresholds_returns_base() {
        let result = resolve_threshold_style(Some(100.0), Some("green"), None, None, None, None);
        assert_eq!(result, Some("green"));
    }

    #[test]
    fn test_resolve_threshold_warn_style_none_falls_through_to_base() {
        // warn_threshold set but warn_style is None → cannot escalate, returns base
        let result = resolve_threshold_style(Some(6.0), Some("green"), Some(5.0), None, None, None);
        assert_eq!(result, Some("green"));
    }

    #[test]
    fn test_resolve_threshold_at_exact_boundary_triggers() {
        // value == warn_threshold → >= fires, returns warn_style
        let result = resolve_threshold_style(
            Some(5.0),
            Some("green"),
            Some(5.0),
            Some("yellow"),
            Some(10.0),
            Some("red"),
        );
        assert_eq!(result, Some("yellow"));
    }

    // --- Hex & 256-color tests (Story 7.1) ---

    #[test]
    fn test_hex_6digit_fg_applies_rgb() {
        // fg:#c3e88d → R=195, G=232, B=141 (AC1)
        let result = apply_style("text", Some("fg:#c3e88d"));
        assert!(
            result.contains("38;2;195;232;141"),
            "expected 24-bit RGB 195,232,141 in: {result:?}"
        );
        assert!(result.contains("text"), "content preserved: {result:?}");
    }

    #[test]
    fn test_hex_3digit_expands_to_rgb() {
        // fg:#fff → expanded to #ffffff → Color::Rgb(255, 255, 255) (AC2)
        let result = apply_style("text", Some("fg:#fff"));
        assert!(
            result.contains("38;2;255;255;255"),
            "expected 24-bit RGB 255,255,255 in: {result:?}"
        );
        assert!(result.contains("text"), "content preserved: {result:?}");
    }

    #[test]
    fn test_hex_3digit_mid_value_expands_correctly() {
        // fg:#80f → R=0x88=136, G=0x00=0, B=0xFF=255
        let result = apply_style("text", Some("fg:#80f"));
        assert!(
            result.contains("38;2;136;0;255"),
            "expected 24-bit RGB 136,0,255 in: {result:?}"
        );
    }

    #[test]
    fn test_256_palette_index_fixed() {
        // fg:220 → Color::Fixed(220) (AC3)
        let result = apply_style("text", Some("fg:220"));
        assert!(
            result.contains("38;5;220"),
            "expected 256-color index 220 in: {result:?}"
        );
        assert!(result.contains("text"), "content preserved: {result:?}");
    }

    #[test]
    fn test_256_palette_index_zero() {
        let result = apply_style("text", Some("fg:0"));
        assert!(
            result.contains("38;5;0"),
            "expected 256-color index 0 in: {result:?}"
        );
    }

    #[test]
    fn test_256_palette_index_max() {
        let result = apply_style("text", Some("fg:255"));
        assert!(
            result.contains("38;5;255"),
            "expected 256-color index 255 in: {result:?}"
        );
    }

    #[test]
    fn test_hex_bg_applies_background() {
        // bg:#1e1e2e → applied as background (AC4)
        let result = apply_style("text", Some("bg:#1e1e2e"));
        // 48;2;R;G;B is the ANSI sequence for 24-bit background color
        assert!(
            result.contains("48;2;30;30;46"),
            "expected 24-bit bg RGB 30,30,46 in: {result:?}"
        );
        assert!(result.contains("text"), "content preserved: {result:?}");
    }

    #[test]
    fn test_unknown_color_token_silent_ignore_regression() {
        // Unrecognized token → content returned unchanged, no ANSI (AC5)
        let result = apply_style("text", Some("fg:notacolor"));
        assert!(!result.contains('\x1b'), "unexpected ANSI in: {result:?}");
        assert_eq!(result, "text");
    }

    #[test]
    fn test_hex_3digit_invalid_chars_ignored() {
        // #xyz contains non-hex chars → must be silently ignored (AC5)
        let result = apply_style("text", Some("fg:#xyz"));
        assert!(
            !result.contains('\x1b'),
            "unexpected ANSI for #xyz: {result:?}"
        );
        assert_eq!(result, "text");
    }

    #[test]
    fn test_sanitize_control_strips_escape_sequences() {
        // A directory name carrying an OSC title-set + cursor-move payload.
        let malicious = "repo\x1b]0;pwned\x07\x1b[1Aclean";
        let out = sanitize_control(malicious);
        assert!(!out.contains('\x1b'), "ESC must be stripped: {out:?}");
        assert!(!out.contains('\x07'), "BEL must be stripped: {out:?}");
        // Only the control bytes are removed; the now-inert printable remnants
        // ("]0;pwned", "[1A") stay but can no longer drive the terminal.
        assert_eq!(out, "repo]0;pwned[1Aclean");
    }

    #[test]
    fn test_sanitize_control_strips_c1_and_whitespace_controls() {
        // C1 control (U+0085 NEL) plus CR/LF/TAB are all dropped.
        let out = sanitize_control("a\u{0085}b\r\nc\td");
        assert_eq!(out, "abcd");
    }

    #[test]
    fn test_sanitize_control_preserves_unicode_and_spaces() {
        // Normal text, spaces, and non-control Unicode are untouched.
        let s = "my project — café 🚀";
        assert_eq!(sanitize_control(s), s);
    }

    #[test]
    fn test_numeric_out_of_u8_range_ignored() {
        // 256 is out of u8 range → silently ignored
        let result = apply_style("text", Some("fg:256"));
        assert!(
            !result.contains('\x1b'),
            "unexpected ANSI for 256: {result:?}"
        );
        assert_eq!(result, "text");
    }

    #[test]
    fn test_strip_ansi_removes_osc_sequences() {
        // OSC 8 hyperlink with ST terminators, and an OSC 0 title with BEL.
        let s = "\x1b]8;;file:/tmp\x1b\\tmp\x1b]8;;\x1b\\ \x1b]0;title\x07end";
        assert_eq!(strip_ansi(s), "tmp end");
        assert_eq!(display_width(s), 7);
    }

    #[test]
    fn test_clean_prompt_output_removes_title_and_shell_marks() {
        let s = "\x1b]7777;0\x07\x1b[31mred\x1b[0m\x1b]0;generic in repo\x07 \x1b]9;9;/tmp\x1b\\";
        assert_eq!(clean_prompt_output(s), "\x1b[31mred\x1b[0m ");
    }

    #[test]
    fn test_clean_prompt_output_keeps_hyperlinks() {
        // A BEL-terminated hyperlink is kept and re-terminated with ST.
        let s = "\x1b]8;;https://x.dev\x07x\x1b]8;;\x07";
        assert_eq!(
            clean_prompt_output(s),
            "\x1b]8;;https://x.dev\x1b\\x\x1b]8;;\x1b\\"
        );
    }

    #[test]
    fn test_clean_prompt_output_removes_readline_markers_and_cr() {
        assert_eq!(
            clean_prompt_output("\x01\x1b[1m\x02bold\r\nnext"),
            "\x1b[1mbold\nnext"
        );
    }

    #[test]
    fn test_clean_prompt_output_drops_unterminated_osc() {
        assert_eq!(clean_prompt_output("ok\x1b]0;never ends"), "ok");
    }

    #[test]
    fn test_osc_ends_at_any_escape() {
        // An ESC that is not `ESC \` ends the OSC and starts the next sequence.
        assert_eq!(strip_ansi("\x1b]0;t\x1b[31mred"), "red");
        assert_eq!(clean_prompt_output("\x1b]0;t\x1b[31mred"), "\x1b[31mred");
        // A hyperlink cut short by an ESC is re-terminated without a stray ESC.
        assert_eq!(
            clean_prompt_output("\x1b]8;;x\x1b[0m"),
            "\x1b]8;;x\x1b\\\x1b[0m"
        );
    }
}
