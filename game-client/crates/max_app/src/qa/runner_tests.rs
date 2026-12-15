use super::*;

#[test]
fn default_config_points_at_the_repository_data() {
    let config = QaConfig::new("qa-out");

    assert!(config.data_dir.ends_with("origins/max-original"));
    assert!(config.assets_dir.ends_with("assets"));
    assert_eq!(config.out_dir, PathBuf::from("qa-out"));
    assert_eq!(config.frame_limit, 40_000);
    assert_eq!(config.max_frames, DEFAULT_MAX_FRAMES);
    assert!(!repo_root().as_os_str().is_empty());
}

#[test]
fn screen_names_and_phase_labels_are_stable() {
    assert_eq!(ScreenName::parse("InGame"), Some(ScreenName::InGame));
    assert_eq!(ScreenName::parse("hot seat"), None);
    assert_eq!(ScreenName::Players.as_str(), "Players");
    assert_eq!(PhaseName::parse("AI"), Some(PhaseName::AiTurn));
    assert_eq!(PhaseName::Finished.as_str(), "Finished");
}
