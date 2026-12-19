use super::*;

/// 官方启动器布局：游戏数据在根目录
#[test]
fn game_data_root_uses_root_when_not_isolated() {
    let dir = mml_testutil::temp_path(format!("legacy-root-{}", uuid::Uuid::new_v4()));
    let version = dir.join(names::VERSION_DIR).join("1.21.4");
    std::fs::create_dir_all(&version).unwrap();
    std::fs::write(version.join("1.21.4.json"), "{}").unwrap();
    std::fs::create_dir_all(dir.join("mods")).unwrap();

    let (root, entries) = game_data_root(&dir, "1.21.4");
    assert_eq!(root, dir);
    assert_eq!(entries, vec![dir.join("mods")]);

    let _ = std::fs::remove_dir_all(&dir);
}

/// HMCL / PCL 的版本隔离：游戏数据在 versions/<id>/ 里，版本 json 与 jar 不算
#[test]
fn game_data_root_uses_version_dir_when_isolated() {
    let dir = mml_testutil::temp_path(format!("legacy-iso-{}", uuid::Uuid::new_v4()));
    let version = dir.join(names::VERSION_DIR).join("1.20.1");
    std::fs::create_dir_all(version.join("mods")).unwrap();
    std::fs::create_dir_all(version.join("PCL")).unwrap();
    std::fs::write(version.join("1.20.1.json"), "{}").unwrap();
    std::fs::write(version.join("1.20.1.jar"), "").unwrap();

    let (root, entries) = game_data_root(&dir, "1.20.1");
    assert_eq!(root, version);
    assert_eq!(entries, vec![version.join("mods")]);

    let _ = std::fs::remove_dir_all(&dir);
}

/// 兼容模式强制版本隔离：无隔离数据的新建版本也固定落在 versions/<id>
#[test]
fn isolated_game_dir_is_always_version_dir() {
    let root = std::path::Path::new("C:/games/.minecraft");
    assert_eq!(
        isolated_game_dir(root, "1.21.4"),
        root.join(names::VERSION_DIR).join("1.21.4")
    );
}

/// 实例配置了外部游戏目录后，所有游戏数据路径都跟着落到 versions/<id>，元数据仍在实例目录
#[test]
fn external_game_dir_redirects_game_data_paths() {
    let game = std::path::PathBuf::from("C:/games/.minecraft/versions/1.21.4");
    let instance = InstanceSettingObj {
        dir: "legacy-test".to_string(),
        game_dir: Some(game.display().to_string()),
        ..Default::default()
    };
    assert_eq!(instance.get_game_path(), game);
    assert_eq!(instance.get_mods_path(), game.join(names::GAME_MODS_DIR));
    assert_eq!(instance.get_saves_path(), game.join(names::GAME_SAVES_DIR));
    assert_eq!(instance.get_resourcepacks_path(), game.join(names::GAME_RESOURCEPACKS_DIR));
    assert_eq!(instance.get_option_file(), game.join(names::OPTION_FILE));
    assert_eq!(instance.get_servers_file(), game.join(names::GAME_SERVER_FILE));
}

/// 无版本清单缓存时也能从版本 json 推出基础实例，并把它强制隔离到 versions/<id>
#[test]
fn build_instance_falls_back_without_manifest_cache() {
    let dir = mml_testutil::temp_path(format!("legacy-build-{}", uuid::Uuid::new_v4()));
    let version_dir = dir.join(names::VERSION_DIR).join("1.20.1");
    std::fs::create_dir_all(&version_dir).unwrap();
    let json = r#"{"id":"1.20.1","libraries":[]}"#;
    std::fs::write(version_dir.join("1.20.1.json"), json).unwrap();

    let versions = list_versions(&dir);
    assert_eq!(versions.len(), 1);
    let instance = build_instance(&dir, &versions[0]).unwrap();
    assert_eq!(instance.version, "1.20.1");
    assert_eq!(instance.name, "1.20.1");
    assert_eq!(
        instance.game_dir.as_deref(),
        Some(isolated_game_dir(&dir, "1.20.1").to_string_lossy().as_ref())
    );

    let _ = std::fs::remove_dir_all(&dir);
}
