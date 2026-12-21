use super::*;

#[test]
fn test_load_state_or_default_when_file_missing_returns_schema_v3_default() {
    let dir = tempfile::tempdir().unwrap();
    let state = load_state_from_dir(dir.path());
    assert_eq!(state.schema_version, 3);
    assert!(state.usage.is_none());
    assert_eq!(state.next_allowed_at_epoch, 0);
}

#[test]
fn test_load_state_or_default_when_json_invalid_returns_default() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("usage-limits-state-v3.json"), "{not json").unwrap();
    let state = load_state_from_dir(dir.path());
    assert_eq!(state.schema_version, 3);
    assert!(state.usage.is_none());
}

#[test]
fn test_load_state_or_default_when_schema_version_unknown_returns_default() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("usage-limits-state-v3.json"),
        r#"{"schema_version":99,"token_fingerprint":null,"usage":null,"next_allowed_at_epoch":0,"rate_limit_until_epoch":0,"consecutive_errors":0,"failed_token_fingerprint":null}"#,
    )
    .unwrap();
    let state = load_state_from_dir(dir.path());
    assert_eq!(state.schema_version, 3);
    assert!(state.usage.is_none());
}

#[test]
fn test_persist_then_load_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = SharedUsageState::default_state();
    state.token_fingerprint = Some("fp-abc123".to_string());
    state.next_allowed_at_epoch = 4_000_000;
    persist_state_to_dir(dir.path(), &state);
    let loaded = load_state_from_dir(dir.path());
    assert_eq!(loaded.token_fingerprint, Some("fp-abc123".to_string()));
    assert_eq!(loaded.next_allowed_at_epoch, 4_000_000);
}

#[test]
fn test_persist_then_load_keeps_absent_window_flags() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = SharedUsageState::default_state();
    state.usage = Some(crate::usage_limits::UsageLimitsData {
        seven_day_pct: 33.0,
        five_hour_absent: true,
        ..Default::default()
    });
    persist_state_to_dir(dir.path(), &state);
    let usage = load_state_from_dir(dir.path())
        .usage
        .expect("usage must survive the round trip");
    assert!(usage.five_hour_absent);
    assert!(!usage.seven_day_absent);
    assert_eq!(usage.seven_day_pct, 33.0);
}

#[test]
fn test_persist_state_produces_no_temp_files_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let state = SharedUsageState::default_state();
    persist_state_to_dir(dir.path(), &state);
    let entries: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(entries, vec!["usage-limits-state-v3.json"]);
}
