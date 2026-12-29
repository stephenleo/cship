/// Retrieve the Claude Code OAuth token from the OS credential store.
/// Returns Err with a descriptive message if the token is not found or the
/// credential tool is not installed.
///
/// Token is held only as a local String for the duration of the API call —
/// never written to disk, cache, stdout, or stderr (NFR-S1).
///
/// The credential store holds a JSON blob of the form:
/// `{"claudeAiOauth":{"accessToken":"sk-ant-oat01-...","refreshToken":"...","expiresAt":...}}`
/// This function extracts `accessToken` from that blob.
///
/// # Credential lookup by OS
///
/// - **macOS**: reads from the system Keychain using
///   `security find-generic-password -a <user> -s <service> -w`, where `<user>`
///   is the login name (`$USER`, else `$LOGNAME`) that Claude Code stores its
///   item under, and `<service>` is `"Claude Code-credentials"` for the default
///   config dir and `"Claude Code-credentials-<hash>"` when `CLAUDE_CONFIG_DIR`
///   is set (see [`keychain_service_name`]). When that finds nothing usable it
///   falls back to the service name alone (see [`keychain_lookup_args`]).
///
/// - **Linux**: attempts `<config dir>/.credentials.json` first (the path Claude
///   Code uses on Linux and WSL2, where gnome-keyring / D-Bus is typically
///   unavailable). Falls back to `secret-tool lookup service <service>` when the
///   file is absent.
///
/// `<config dir>` is `CLAUDE_CONFIG_DIR` when set, else `~/.claude` (see
/// [`claude_config_dir`]), so a session started with its own `CLAUDE_CONFIG_DIR`
/// reads that account's credential instead of the default one.
///
/// # Error cases
///
/// The function returns `Err(String)` in these situations:
///
/// - **Credential tool not found**: the OS binary (`security` on macOS,
///   `secret-tool` on Linux) was not found on `PATH` — returns a
///   platform-specific install hint. On Linux this only triggers after
///   `<config dir>/.credentials.json` is also absent.
///
/// - **Credential not found** (subprocess exits non-zero, or credentials
///   file absent with no secret-tool fallback): returns
///   `"Claude Code credentials not found — authenticate in Claude Code first"`.
///
/// - **Malformed credential**: subprocess exits 0 but the JSON blob does not
///   contain `claudeAiOauth.accessToken` (or the token string is empty):
///   returns `"Claude Code credentials found but access token could not be
///   parsed — credential may be malformed"`.
///
/// # Token expiry
///
/// `get_oauth_token` cannot detect whether the returned token is expired or
/// has been revoked by the API. It extracts whatever is stored in the OS
/// credential store. Token expiry manifests as HTTP 401 from the Anthropic
/// API. Callers that need to distinguish "no token" from "expired token"
/// should probe the `Ok`/`Err` result: `Ok(_)` means a token was found (may
/// still be expired); `Err` containing `"not found"` means no credential is
/// stored.
///
/// Default service name verified against live Claude Code credential store: "Claude Code-credentials"
/// Reference: <https://codelynx.dev/posts/claude-code-usage-limits-statusline>
#[cfg(target_os = "macos")]
pub fn get_oauth_token() -> Result<String, String> {
    // CI gap: macOS path only compiled on target_os = "macos".
    // Validated by code review only — cannot be tested in WSL2/ubuntu CI.
    //
    // `security find-generic-password ... -w` prints the stored password (the
    // JSON blob) to stdout and exits 0 on success, non-zero if not found.
    let service = keychain_service_name(config_dir_env().as_deref());
    let account = ["USER", "LOGNAME"]
        .into_iter()
        .filter_map(|var| std::env::var(var).ok())
        .find(|v| !v.is_empty());
    first_token(
        "security",
        &keychain_lookup_args(&service, account.as_deref()),
    )
}

/// The `security` argument lists to try, in order, for the macOS credential.
/// The service name is not always unique: a keychain can hold a second
/// `Claude Code-credentials` item (seen with the account `unknown`) that
/// `security` returns first. Claude Code stores its own item under the login
/// name, so that account is tried first, then the service name alone, which is
/// how cship looked it up before and still finds an item stored under another
/// account.
#[cfg(any(target_os = "macos", test))]
fn keychain_lookup_args(service: &str, account: Option<&str>) -> Vec<Vec<String>> {
    let mut attempts = Vec::new();
    if let Some(account) = account {
        attempts.push(
            ["find-generic-password", "-a", account, "-s", service, "-w"]
                .map(String::from)
                .to_vec(),
        );
    }
    attempts.push(
        ["find-generic-password", "-s", service, "-w"]
            .map(String::from)
            .to_vec(),
    );
    attempts
}

/// Run `tool` with each argument list in turn and return the first token found.
/// When none yields a token, the last attempt's error is returned.
#[cfg(any(target_os = "macos", all(test, not(target_os = "windows"))))]
fn first_token(tool: &str, attempts: &[Vec<String>]) -> Result<String, String> {
    let mut last =
        Err("Claude Code credentials not found — authenticate in Claude Code first".into());
    for args in attempts {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        last = get_oauth_token_with_cmd(tool, &args);
        if last.is_ok() {
            break;
        }
    }
    last
}

#[cfg(target_os = "linux")]
pub fn get_oauth_token() -> Result<String, String> {
    // Primary path: read <config dir>/.credentials.json directly.
    // Claude Code on Linux (including WSL2) stores credentials as a JSON file at this
    // well-known path. This avoids requiring a running gnome-keyring / D-Bus session,
    // which is unavailable in WSL2 by default.
    if let Some(token) = read_credentials_file() {
        return Ok(token);
    }

    // Fallback: secret-tool (for users with a running gnome-keyring).
    let service = keychain_service_name(config_dir_env().as_deref());
    get_oauth_token_with_cmd("secret-tool", &["lookup", "service", &service])
}

/// Read `<config dir>/.credentials.json` and extract the OAuth access token.
/// Returns `None` if the file is absent, unreadable, or malformed.
#[cfg(target_os = "linux")]
fn read_credentials_file() -> Option<String> {
    let path = claude_config_dir()?.join(".credentials.json");
    let contents = std::fs::read_to_string(&path).ok()?;
    extract_access_token(contents.trim())
}

/// Returns the user's effective home directory, checked in priority order:
/// 1. `CLAUDE_HOME` env var (explicit override for non-standard installs, all platforms)
/// 2. `HOME` env var (Unix standard; also set by Git Bash / WSL on Windows)
/// 3. `USERPROFILE` env var (Windows native; Claude Code stores .claude here)
///
/// # Note on `CLAUDE_HOME`
///
/// `CLAUDE_HOME` must point to the *parent* of `.claude`, not to `.claude` itself.
/// e.g. `CLAUDE_HOME=/home/user` (the parent of `.claude`, not `.claude` itself)
pub(crate) fn home_dir() -> Option<std::path::PathBuf> {
    for var in ["CLAUDE_HOME", "HOME", "USERPROFILE"] {
        if let Ok(h) = std::env::var(var)
            && !h.is_empty()
        {
            return Some(std::path::PathBuf::from(h));
        }
    }
    None
}

/// `CLAUDE_CONFIG_DIR` when set to a non-empty value. Claude Code treats an empty
/// value as unset, and so does cship.
fn config_dir_env() -> Option<String> {
    std::env::var("CLAUDE_CONFIG_DIR")
        .ok()
        .filter(|d| !d.is_empty())
}

/// Unicode NFC form of a `CLAUDE_CONFIG_DIR` value. Claude Code normalises the
/// config dir this way before using it as a path or hashing it, so a value with
/// decomposed characters (e.g. `e` + combining acute, as macOS file APIs return)
/// must be composed first or cship looks somewhere Claude Code never wrote.
fn nfc(dir: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    dir.nfc().collect()
}

/// Serialises tests that mutate process-global env vars read by [`home_dir`] and
/// [`claude_config_dir`] (`HOME`, `USERPROFILE`, `CLAUDE_HOME`, `CLAUDE_CONFIG_DIR`).
#[cfg(test)]
pub(crate) static TEST_ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Claude Code's config directory for this session: `CLAUDE_CONFIG_DIR` when set,
/// otherwise `.claude` under [`home_dir`]. Claude Code launches the statusline with
/// the session's environment, so this is the directory of the account in use.
pub(crate) fn claude_config_dir() -> Option<std::path::PathBuf> {
    resolve_config_dir(config_dir_env(), home_dir())
}

/// Whether `a` and `b` name the same existing file or directory, after
/// resolving symlinks and relative paths. A path that does not exist matches
/// nothing.
pub(crate) fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Claude Code's config directory for a given home: `CLAUDE_CONFIG_DIR` when
/// set, otherwise `<home>/.claude`. `cship doctor` uses it so it reads the same
/// directory as the rest of cship.
pub(crate) fn claude_config_dir_in(home: &std::path::Path) -> std::path::PathBuf {
    resolve_config_dir(config_dir_env(), Some(home.to_path_buf()))
        .unwrap_or_else(|| home.join(".claude"))
}

fn resolve_config_dir(
    config_dir: Option<String>,
    home: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    match config_dir.filter(|d| !d.is_empty()) {
        Some(dir) => Some(std::path::PathBuf::from(nfc(&dir))),
        None => home.map(|h| h.join(".claude")),
    }
}

/// Keychain service name Claude Code stores the OAuth credential under.
///
/// Mirrors Claude Code: the default config dir uses `"Claude Code-credentials"`;
/// a session with `CLAUDE_CONFIG_DIR` set appends `-` and the first 8 hex chars of
/// the SHA-256 of that value, e.g. `"Claude Code-credentials-1e91dd84"` for
/// `/Users/me/.claude-work`. The value is NFC-normalised and otherwise hashed as
/// given (no tilde expansion or path canonicalisation), the same as Claude Code does.
#[cfg_attr(target_os = "windows", allow(dead_code))]
fn keychain_service_name(config_dir: Option<&str>) -> String {
    use sha2::{Digest, Sha256};
    const BASE: &str = "Claude Code-credentials";
    match config_dir.filter(|d| !d.is_empty()) {
        None => BASE.to_string(),
        Some(dir) => {
            let digest = Sha256::digest(nfc(dir).as_bytes());
            let hex: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
            format!("{BASE}-{hex}")
        }
    }
}

/// Shared, cross-process cache directory for cship's own state (currently just
/// the usage-limits coordinator). Lives under the Claude config dir so it moves
/// with `CLAUDE_CONFIG_DIR` overrides and is naturally per-user.
pub(crate) fn cship_shared_cache_dir() -> Option<std::path::PathBuf> {
    cship_shared_cache_dir_from(claude_config_dir())
}

/// Pure decision logic behind `cship_shared_cache_dir()`, taking its input
/// explicitly so it is unit-testable without mutating process-wide env vars.
fn cship_shared_cache_dir_from(
    config_dir: Option<std::path::PathBuf>,
) -> Option<std::path::PathBuf> {
    config_dir.map(|d| d.join("cship").join("cache"))
}

#[cfg(target_os = "windows")]
pub fn get_oauth_token() -> Result<String, String> {
    let path = claude_config_dir()
        .ok_or_else(|| {
            "Cannot locate home directory — set CLAUDE_HOME to your .claude folder parent"
                .to_string()
        })?
        .join(".credentials.json");
    let contents = std::fs::read_to_string(&path).map_err(|_| {
        format!(
            "Claude Code credentials not found at {} — authenticate in Claude Code first",
            path.display()
        )
    })?;
    extract_access_token(contents.trim()).ok_or_else(|| {
        "Claude Code credentials found but access token could not be parsed — credential may be malformed".into()
    })
}

/// The browser build has no credential store, so usage limits come only from
/// stdin and the account module renders nothing.
#[cfg(target_arch = "wasm32")]
pub fn get_oauth_token() -> Result<String, String> {
    Err("no Claude Code credential store in the browser".into())
}

#[cfg(not(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows",
    target_arch = "wasm32"
)))]
compile_error!("cship: get_oauth_token() is only supported on macOS, Linux, and Windows");

/// Inner implementation with injectable command name for testability.
/// `tool` is the binary; `args` are the arguments passed to it.
#[cfg(not(target_os = "windows"))]
fn get_oauth_token_with_cmd(tool: &str, args: &[&str]) -> Result<String, String> {
    use std::process::Command;

    let mut cmd = Command::new(tool);
    cmd.args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());

    let child = match cmd.spawn() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(install_hint(tool));
        }
        Err(e) => return Err(format!("failed to invoke {tool}: {e}")),
        Ok(child) => child,
    };

    let output = match child.wait_with_output() {
        Err(e) => return Err(format!("failed to wait for {tool}: {e}")),
        Ok(o) => o,
    };

    if !output.status.success() {
        return Err("Claude Code credentials not found — authenticate in Claude Code first".into());
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let raw = raw.trim();

    // The credential store holds a JSON blob; extract the access token.
    extract_access_token(raw).ok_or_else(|| {
        "Claude Code credentials found but access token could not be parsed — credential may be malformed".into()
    })
}

/// Parse `{"claudeAiOauth":{"accessToken":"...","refreshToken":"...",...}}` and return the token.
fn extract_access_token(json: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let token = v
        .get("claudeAiOauth")?
        .get("accessToken")?
        .as_str()?
        .to_string();
    if token.is_empty() { None } else { Some(token) }
}

/// Return the platform-specific install hint for a missing credential tool.
#[cfg(not(target_os = "windows"))]
fn install_hint(tool: &str) -> String {
    match tool {
        "secret-tool" => {
            "secret-tool not found — install with: sudo apt install libsecret-tools".into()
        }
        "security" => {
            // Rare on macOS; `security` ships with the OS.
            "security command not found — reinstall macOS command line tools: xcode-select --install"
                .into()
        }
        other => format!("{other} not found"),
    }
}

/// Derive a non-reversible fingerprint from an OAuth token.
///
/// Returns the last 16 characters of the token string. OAuth tokens are
/// high-entropy random strings, so the suffix is effectively unique per
/// token without being reversible to the full credential.
///
/// Used by cache readers to detect account switches (different token →
/// different fingerprint → cache miss).
pub(crate) fn token_fingerprint(token: &str) -> String {
    let mut start = token.len().saturating_sub(16);
    while !token.is_char_boundary(start) {
        start += 1;
    }
    token[start..].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    // These tests exercise the Linux path only; macOS path is validated by code review.

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_tool_not_found_returns_install_hint() {
        // A non-existent binary triggers io::ErrorKind::NotFound on spawn.
        let result =
            get_oauth_token_with_cmd("cship_nonexistent_tool_xyz", &["lookup", "service", "test"]);
        assert!(result.is_err());
        let msg = result.unwrap_err();
        assert!(
            msg.contains("not found"),
            "expected 'not found' in error: {msg}"
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_nonzero_exit_returns_credential_not_found_error() {
        // `/bin/sh -c "exit 1"` always exits with code 1 — simulates "credential not found".
        // Uses absolute path so the test is independent of PATH on any CI runner.
        let result = get_oauth_token_with_cmd("/bin/sh", &["-c", "exit 1"]);
        assert!(result.is_err());
        let msg = result.unwrap_err();
        assert!(
            msg.contains("authenticate in Claude Code first"),
            "expected credential-not-found hint in error: {msg}"
        );
    }

    #[test]
    fn test_keychain_lookup_tries_login_account_first() {
        assert_eq!(
            keychain_lookup_args("Claude Code-credentials", Some("alice")),
            vec![
                vec![
                    "find-generic-password",
                    "-a",
                    "alice",
                    "-s",
                    "Claude Code-credentials",
                    "-w"
                ],
                vec![
                    "find-generic-password",
                    "-s",
                    "Claude Code-credentials",
                    "-w"
                ],
            ]
        );
        assert_eq!(
            keychain_lookup_args("Claude Code-credentials", None),
            vec![vec![
                "find-generic-password",
                "-s",
                "Claude Code-credentials",
                "-w"
            ]]
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_first_token_falls_back_and_stops_at_first_success() {
        let json =
            |t: &str| format!(r#"printf '%s' '{{"claudeAiOauth":{{"accessToken":"{t}"}}}}'"#);
        let args = |script: String| vec!["-c".to_string(), script];
        // The account lookup misses, the service-only lookup finds the token.
        let got = first_token(
            "/bin/sh",
            &[args("exit 1".into()), args(json("sk-fallback"))],
        );
        assert_eq!(got.as_deref(), Ok("sk-fallback"));
        // The account lookup wins; the later attempt is never used.
        let got = first_token(
            "/bin/sh",
            &[args(json("sk-account")), args(json("sk-other"))],
        );
        assert_eq!(got.as_deref(), Ok("sk-account"));
        // A malformed item under the account falls through to the next lookup.
        let got = first_token(
            "/bin/sh",
            &[args("printf '{}'".into()), args(json("sk-fallback"))],
        );
        assert_eq!(got.as_deref(), Ok("sk-fallback"));
        // Nothing found: the last error is returned.
        let err = first_token("/bin/sh", &[args("exit 1".into()), args("exit 1".into())]);
        assert!(
            err.unwrap_err()
                .contains("authenticate in Claude Code first")
        );
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_successful_token_extraction() {
        // Use `/bin/sh` (absolute path, present on both macOS and Linux) to emit a JSON blob.
        let json = r#"{"claudeAiOauth":{"accessToken":"sk-ant-test-token","refreshToken":"rt","expiresAt":9999}}"#;
        let script = format!("printf '%s' '{json}'");
        let result = get_oauth_token_with_cmd("/bin/sh", &["-c", &script]);
        assert!(result.is_ok(), "expected Ok, got: {:?}", result);
        assert_eq!(result.unwrap(), "sk-ant-test-token");
    }

    #[test]
    fn test_extract_access_token_valid_json() {
        let json = r#"{"claudeAiOauth":{"accessToken":"sk-ant-oat01-abc","refreshToken":"rt","expiresAt":1234567890,"scopes":["read"]}}"#;
        assert_eq!(
            extract_access_token(json),
            Some("sk-ant-oat01-abc".to_string())
        );
    }

    #[test]
    fn test_extract_access_token_missing_field() {
        let json = r#"{"claudeAiOauth":{"refreshToken":"rt"}}"#;
        assert_eq!(extract_access_token(json), None);
    }

    #[test]
    fn test_extract_access_token_invalid_json() {
        assert_eq!(extract_access_token("not json"), None);
    }

    #[test]
    fn test_extract_access_token_empty_token() {
        let json = r#"{"claudeAiOauth":{"accessToken":""}}"#;
        assert_eq!(extract_access_token(json), None);
    }

    /// Write a `.credentials.json` holding `token` into `dir` (created if absent).
    #[cfg(target_os = "linux")]
    fn write_credentials(dir: &std::path::Path, token: &str) {
        std::fs::create_dir_all(dir).unwrap();
        let json = format!(
            r#"{{"claudeAiOauth":{{"accessToken":"{token}","refreshToken":"rt","expiresAt":9999}}}}"#
        );
        std::fs::write(dir.join(".credentials.json"), json).unwrap();
    }

    /// Run `f` with `HOME` set to `home`, `CLAUDE_CONFIG_DIR` set to `config_dir`
    /// (removed when `None`) and `CLAUDE_HOME` removed, then restore all three.
    /// Holds [`TEST_ENV_LOCK`] so the caller's own shell env and other env-mutating
    /// tests cannot leak in.
    #[cfg(target_os = "linux")]
    fn with_credential_env<T>(
        home: &std::path::Path,
        config_dir: Option<&std::path::Path>,
        f: impl FnOnce() -> T,
    ) -> T {
        const VARS: [&str; 3] = ["HOME", "CLAUDE_HOME", "CLAUDE_CONFIG_DIR"];
        let _guard = TEST_ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let saved = VARS.map(std::env::var_os);
        // SAFETY: guarded by TEST_ENV_LOCK; restored below before the lock is released.
        unsafe {
            std::env::set_var("HOME", home);
            std::env::remove_var("CLAUDE_HOME");
            match config_dir {
                Some(dir) => std::env::set_var("CLAUDE_CONFIG_DIR", dir),
                None => std::env::remove_var("CLAUDE_CONFIG_DIR"),
            }
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        for (var, value) in VARS.iter().zip(saved) {
            // SAFETY: guarded by TEST_ENV_LOCK.
            unsafe {
                match value {
                    Some(v) => std::env::set_var(var, v),
                    None => std::env::remove_var(var),
                }
            }
        }
        result.unwrap_or_else(|e| std::panic::resume_unwind(e))
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_read_credentials_file_valid() {
        let home = tempfile::tempdir().unwrap();
        write_credentials(&home.path().join(".claude"), "sk-ant-file-token");
        let result = with_credential_env(home.path(), None, read_credentials_file);
        assert_eq!(result.as_deref(), Some("sk-ant-file-token"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_read_credentials_file_prefers_claude_config_dir() {
        let home = tempfile::tempdir().unwrap();
        write_credentials(&home.path().join(".claude"), "sk-ant-default-token");
        let config_dir = tempfile::tempdir().unwrap();
        write_credentials(config_dir.path(), "sk-ant-config-dir-token");
        let result =
            with_credential_env(home.path(), Some(config_dir.path()), read_credentials_file);
        assert_eq!(result.as_deref(), Some("sk-ant-config-dir-token"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_read_credentials_file_does_not_fall_back_to_home() {
        // An account with no credential file must not read the default account's.
        let home = tempfile::tempdir().unwrap();
        write_credentials(&home.path().join(".claude"), "sk-ant-default-token");
        let config_dir = tempfile::tempdir().unwrap();
        let result =
            with_credential_env(home.path(), Some(config_dir.path()), read_credentials_file);
        assert_eq!(result, None);
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_install_hint_secret_tool() {
        let hint = install_hint("secret-tool");
        assert!(hint.contains("sudo apt install libsecret-tools"), "{hint}");
    }

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn test_install_hint_security() {
        let hint = install_hint("security");
        assert!(hint.contains("xcode-select"), "{hint}");
    }

    #[test]
    fn test_keychain_service_name_default_dir_is_unsuffixed() {
        assert_eq!(keychain_service_name(None), "Claude Code-credentials");
        // Claude Code treats an empty CLAUDE_CONFIG_DIR as unset.
        assert_eq!(keychain_service_name(Some("")), "Claude Code-credentials");
    }

    #[test]
    fn test_keychain_service_name_custom_dir_matches_claude_code() {
        // Expected values from Claude Code's own derivation:
        // `-` + sha256(CLAUDE_CONFIG_DIR).hex().substring(0, 8)
        assert_eq!(
            keychain_service_name(Some("/Users/me/.claude-work")),
            "Claude Code-credentials-1e91dd84"
        );
        assert_eq!(
            keychain_service_name(Some("/home/me/.claude-personal")),
            "Claude Code-credentials-d20442b7"
        );
    }

    #[test]
    fn test_keychain_service_name_normalises_to_nfc() {
        // Claude Code hashes the NFC form, so a decomposed "e\u{301}" must give the
        // same service name as the composed "\u{e9}".
        let composed = "/Users/Jos\u{e9}/.claude-work";
        let decomposed = "/Users/Jose\u{301}/.claude-work";
        assert_eq!(
            keychain_service_name(Some(composed)),
            "Claude Code-credentials-cf8a19d4"
        );
        assert_eq!(
            keychain_service_name(Some(decomposed)),
            "Claude Code-credentials-cf8a19d4"
        );
    }

    #[test]
    fn test_resolve_config_dir_normalises_to_nfc() {
        use std::path::PathBuf;
        assert_eq!(
            resolve_config_dir(Some("/home/Jose\u{301}/.claude-work".into()), None),
            Some(PathBuf::from("/home/Jos\u{e9}/.claude-work"))
        );
    }

    #[test]
    fn test_resolve_config_dir_prefers_claude_config_dir() {
        use std::path::PathBuf;
        assert_eq!(
            resolve_config_dir(
                Some("/home/me/.claude-work".into()),
                Some(PathBuf::from("/home/me"))
            ),
            Some(PathBuf::from("/home/me/.claude-work"))
        );
    }

    #[test]
    fn test_resolve_config_dir_falls_back_to_home_dot_claude() {
        use std::path::PathBuf;
        let home = Some(PathBuf::from("/home/me"));
        let expected = Some(PathBuf::from("/home/me/.claude"));
        assert_eq!(resolve_config_dir(None, home.clone()), expected);
        assert_eq!(resolve_config_dir(Some(String::new()), home), expected);
        assert_eq!(resolve_config_dir(None, None), None);
    }

    #[test]
    fn test_token_fingerprint_returns_last_16_chars() {
        assert_eq!(
            token_fingerprint("sk-ant-oat01-abcdefghijklmnop"),
            "abcdefghijklmnop"
        );
    }

    #[test]
    fn test_token_fingerprint_short_token_returns_full() {
        assert_eq!(token_fingerprint("short"), "short");
    }

    #[test]
    fn test_token_fingerprint_exactly_16_chars() {
        assert_eq!(token_fingerprint("0123456789abcdef"), "0123456789abcdef");
    }

    #[test]
    fn test_token_fingerprint_empty_returns_empty() {
        assert_eq!(token_fingerprint(""), "");
    }

    // ── cship_shared_cache_dir ───────────────────────────────────────────────

    #[test]
    fn test_cship_shared_cache_dir_is_claude_config_dir_slash_cship_slash_cache() {
        assert_eq!(
            cship_shared_cache_dir_from(Some(std::path::PathBuf::from("/explicit/config"))),
            Some(std::path::PathBuf::from("/explicit/config/cship/cache"))
        );
    }

    #[test]
    fn test_cship_shared_cache_dir_none_when_config_dir_none() {
        assert_eq!(cship_shared_cache_dir_from(None), None);
    }
}
