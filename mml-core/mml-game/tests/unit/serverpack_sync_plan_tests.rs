//! 清单同步计划的纯函数用例

use std::collections::BTreeMap;

use crate::serverpack::{
    serverpack_obj::{
        ServerChunkFileObj, ServerChunkIndexObj, ServerChunkPartObj, ServerDownloadSourceObj,
        ServerInfoObj, ServerPackObj, ServerUpdateOnceObj,
    },
    sync_plan,
};

/// 一份最小清单
fn pack() -> ServerPackObj {
    ServerPackObj {
        source_base: "https://main.example/pack".to_string(),
        ..Default::default()
    }
}

/// 一条规则
fn rule(file: &str, generation: i64) -> ServerUpdateOnceObj {
    ServerUpdateOnceObj {
        file: file.to_string(),
        generation,
        enabled: true,
        url: format!("https://main.example/pack/files/{file}"),
        sha1: Some("a".repeat(40)),
        sha256: None,
        optional: false,
        ..Default::default()
    }
}

#[test]
fn candidates_replace_from_and_keep_origin_last() {
    let sources = vec![ServerDownloadSourceObj {
        from: "https://main.example/pack/".to_string(),
        to: "https://mirror.example/pack".to_string(),
    }];
    let list = sync_plan::source_candidates(
        "https://main.example/pack/files/mods/a.jar",
        &sources,
        "https://main.example/pack",
    );
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].url, "https://mirror.example/pack/files/mods/a.jar");
    assert_eq!(list[0].source, "https://mirror.example/pack/");
    assert_eq!(list[1].url, "https://main.example/pack/files/mods/a.jar");
}

#[test]
fn candidates_default_from_uses_manifest_base() {
    let sources = vec![ServerDownloadSourceObj {
        from: String::new(),
        to: "https://mirror.example/pack/".to_string(),
    }];
    let list = sync_plan::source_candidates(
        "https://main.example/pack/files/a.jar",
        &sources,
        "https://main.example/pack",
    );
    assert_eq!(list[0].url, "https://mirror.example/pack/files/a.jar");
}

#[test]
fn chunk_of_accepts_valid_index() {
    let entry = ServerChunkFileObj {
        size: 10,
        sha256: "b".repeat(64),
        chunk_size: 4,
        parts: vec![
            ServerChunkPartObj { size: 4, sha256: "c".repeat(64) },
            ServerChunkPartObj { size: 4, sha256: "d".repeat(64) },
            ServerChunkPartObj { size: 2, sha256: "e".repeat(64) },
        ],
    };
    let plan = sync_plan::chunk_of(&entry).expect("合法索引应通过");
    assert_eq!(plan.parts.len(), 3);
}

#[test]
fn chunk_of_rejects_broken_index() {
    let mut entry = ServerChunkFileObj {
        size: 10,
        sha256: "b".repeat(64),
        chunk_size: 4,
        parts: vec![
            ServerChunkPartObj { size: 4, sha256: "c".repeat(64) },
            ServerChunkPartObj { size: 6, sha256: "d".repeat(64) },
        ],
    };
    assert!(sync_plan::chunk_of(&entry).is_none(), "片数应先于片段校验");
    entry.parts = vec![
        ServerChunkPartObj { size: 4, sha256: "c".repeat(64) },
        ServerChunkPartObj { size: 4, sha256: "d".repeat(64) },
        ServerChunkPartObj { size: 2, sha256: "e".repeat(64) },
    ];
    entry.chunk_size = 9 * 1024 * 1024;
    assert!(sync_plan::chunk_of(&entry).is_none(), "片大小超过 8 MiB 应拒绝");
}

#[test]
fn update_once_first_round_applies_and_same_round_skips() {
    let mut new = pack();
    new.update_once = vec![rule("config/a.cfg", 2)];
    let pending = sync_plan::pending_update_once(None, &new, "");
    assert_eq!(pending.len(), 1);

    let mut old = pack();
    old.update_once = vec![rule("config/a.cfg", 2)];
    assert!(sync_plan::pending_update_once(Some(&old), &new, "").is_empty());

    let mut higher = new.clone();
    higher.update_once = vec![rule("config/a.cfg", 3)];
    assert_eq!(sync_plan::pending_update_once(Some(&old), &higher, "").len(), 1);
}

#[test]
fn update_once_disabled_and_invalid_are_skipped() {
    let mut new = pack();
    let mut off = rule("config/a.cfg", 1);
    off.enabled = false;
    let mut bad = rule("config/b.cfg", 0);
    bad.url.clear();
    new.update_once = vec![off, bad];
    assert!(sync_plan::pending_update_once(None, &new, "").is_empty());
}

#[test]
fn update_once_paths_cover_both_manifests() {
    let mut old = pack();
    old.update_once = vec![rule("a.cfg", 1)];
    let mut new = pack();
    new.update_once = vec![rule("b.cfg", 1)];
    let paths = sync_plan::update_once_paths(&[&new, &old]);
    assert!(paths.contains("a.cfg"));
    assert!(paths.contains("b.cfg"));
}

#[test]
fn plan_for_reads_chunks_only_for_known_files() {
    let mut new = pack();
    let entry = ServerChunkFileObj {
        size: 4,
        sha256: "b".repeat(64),
        chunk_size: 4,
        parts: vec![ServerChunkPartObj { size: 4, sha256: "c".repeat(64) }],
    };
    let mut files = BTreeMap::new();
    files.insert("mods/a.jar".to_string(), entry);
    files.insert("mods/unknown.jar".to_string(), ServerChunkFileObj {
        size: 4,
        sha256: "b".repeat(64),
        chunk_size: 4,
        parts: vec![ServerChunkPartObj { size: 4, sha256: "c".repeat(64) }],
    });
    new.chunks = Some(ServerChunkIndexObj {
        version: 1,
        whole_file_sources: Vec::new(),
        files,
    });
    new.online_list = vec![crate::serverpack::serverpack_obj::ServerItemObj {
        file: "mods/a.jar".to_string(),
        url: Some("https://main.example/pack/files/mods/a.jar".to_string()),
        ..Default::default()
    }];
    let plan = sync_plan::plan_for(&new, ["https://main.example/pack/files/mods/a.jar"]);
    assert!(plan.chunk_for("https://main.example/pack/files/mods/a.jar").is_some());
    // 清单里没有的地址没有分片
    assert!(plan.chunk_for("https://main.example/pack/files/other.jar").is_none());
}

#[test]
fn info_notes_accepts_string_and_array() {
    let text: ServerInfoObj = serde_json::from_str(
        r#"{"Version":1,"PackVersion":"1.0.0","Name":"P","Sha1":"","Notes":"单条"}"#,
    )
    .unwrap();
    assert_eq!(text.notes, ["单条"]);
    let list: ServerInfoObj = serde_json::from_str(
        r#"{"Version":1,"Notes":["A","B"]}"#,
    )
    .unwrap();
    assert_eq!(list.notes, ["A", "B"]);
}

#[test]
fn update_once_reapplies_when_pack_version_changes() {
    let mut new = pack();
    new.pack_version_info = "1.1.0".to_string();
    new.update_once = vec![rule("config/a.cfg", 2)];
    let mut old = pack();
    old.update_once = vec![rule("config/a.cfg", 2)];

    // 轮次没变，但包版本换了：重新生效一次
    assert_eq!(
        sync_plan::pending_update_once(Some(&old), &new, "1.0.0").len(),
        1
    );
    // 同一版本不再重复
    assert!(sync_plan::pending_update_once(Some(&old), &new, "1.1.0").is_empty());
    // 没有版本信息时退回轮次判断
    new.pack_version_info.clear();
    assert!(sync_plan::pending_update_once(Some(&old), &new, "1.0.0").is_empty());
}
