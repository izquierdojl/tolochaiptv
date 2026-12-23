//! Specification 005, block D: the backup file (contracts/backup-format.md; SC-013, SC-015).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Cursor;
use std::sync::Arc;

use tolocha_core::identity::ChannelKey;
use tolocha_core::model::{
    Favorite, GuideMode, Language, PlaylistId, PlaylistName, RefreshPolicy, Timestamp,
};
use tolocha_core::ports::{
    PlaylistDraft, SecretBackend, SecretId, SecretStore, Store, StoredSource,
};
use tolocha_core::redact::SecretUrl;
use tolocha_core::testing::MemSecretStore;
use tolocha_store::backup::{BackupError, Backups, ImportMode, check_header};
use tolocha_store::changes::SqliteChanges;
use tolocha_store::store::SqliteStore;

const PASSWORD: &str = "contraseña de prueba";

struct Device {
    store: SqliteStore,
    secrets: Arc<MemSecretStore>,
    backups: Backups,
}

fn device() -> Device {
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let secrets = Arc::new(MemSecretStore::new(SecretBackend::System));
    let changes = SqliteChanges::new(store.clone(), secrets.clone());
    Device {
        backups: Backups::new(store.clone(), changes),
        store,
        secrets,
    }
}

fn add_url(d: &Device, name: &str, url: &str) -> PlaylistId {
    let url = SecretUrl::new(url.to_owned());
    let has_secret = url.has_credentials();
    let id = d
        .store
        .upsert_playlist(&draft(
            name,
            StoredSource::Url {
                redacted: url.redacted(),
                url: (!has_secret).then(|| url.clone()),
                has_secret,
            },
        ))
        .unwrap();
    if has_secret {
        d.secrets.put(SecretId::Playlist(id), &url).unwrap();
    }
    id
}

fn draft(name: &str, source: StoredSource) -> PlaylistDraft {
    PlaylistDraft {
        id: None,
        name: PlaylistName::new(name).unwrap(),
        source,
        user_agent: Some("agent".into()),
        referrer: None,
        refresh: RefreshPolicy::Never,
        last_used_at: Timestamp(1),
        guide_mode: GuideMode::Off,
        guide_custom: None,
    }
}

fn add_file(d: &Device, name: &str, content: &[u8]) -> PlaylistId {
    let path = d.store.dir().join(format!("{name}.m3u"));
    std::fs::write(&path, content).unwrap();
    d.store
        .upsert_playlist(&draft(name, StoredSource::File { path }))
        .unwrap()
}

fn key(text: &str) -> ChannelKey {
    text.parse().unwrap()
}

fn favorite(d: &Device, id: PlaylistId, keys: &[&str]) {
    let favorites: Vec<Favorite> = keys
        .iter()
        .enumerate()
        .map(|(position, k)| Favorite {
            playlist_id: id,
            key: key(k),
            position: u32::try_from(position).unwrap(),
            last_known_name: (*k).to_owned(),
        })
        .collect();
    d.store.set_favorites(id, &favorites).unwrap();
}

fn export(d: &Device) -> Vec<u8> {
    let mut out = Vec::new();
    d.backups
        .export(PASSWORD, "Equipo", "0.5.0", &mut out)
        .unwrap();
    out
}

fn import(d: &Device, file: &[u8], mode: ImportMode) -> Result<(), BackupError> {
    let opened = d.backups.open(&mut Cursor::new(file), PASSWORD)?;
    d.backups.apply(opened, mode).map(drop)
}

fn names(d: &Device) -> Vec<String> {
    let mut names: Vec<_> = d
        .store
        .playlists()
        .unwrap()
        .iter()
        .map(|p| p.name.as_str().to_owned())
        .collect();
    names.sort();
    names
}

fn favorites_of(d: &Device, name: &str) -> Vec<String> {
    let list = d
        .store
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.name.as_str() == name)
        .unwrap();
    d.store
        .favorites(list.id)
        .unwrap()
        .iter()
        .map(|f| f.key.to_string())
        .collect()
}

fn sample() -> Device {
    let d = device();
    let a = add_url(&d, "Casa", "http://user:secret@a.test/list");
    favorite(&d, a, &["id:b", "id:a"]);
    d.store.set_group_hidden(a, "cine", true).unwrap();
    d.store
        .record_play(a, &key("id:a"), "A", Timestamp(5))
        .unwrap();
    add_file(&d, "Archivo", b"#EXTM3U\n#EXTINF:-1,Uno\nhttp://a.test/1\n");
    let mut settings = d.store.settings().unwrap();
    settings.language = Language::En;
    d.store.save_settings(&settings).unwrap();
    d
}

#[test]
fn everything_comes_back_on_another_device() {
    let from = sample();
    let file = export(&from);
    assert_eq!(&file[..8], b"TOLOCHAB");
    let text = String::from_utf8_lossy(&file);
    for hidden in ["a.test", "secret", "Casa"] {
        assert!(!text.contains(hidden), "{hidden} is readable");
    }

    let to = device();
    let opened = to.backups.open(&mut Cursor::new(&file), PASSWORD).unwrap();
    let summary = opened.summary();
    assert_eq!(summary.device_name, "Equipo");
    assert_eq!(summary.lists, ["Archivo", "Casa"]);
    assert!(summary.without_content.is_empty());
    to.backups.apply(opened, ImportMode::Replace).unwrap();

    assert_eq!(names(&to), names(&from));
    assert_eq!(favorites_of(&to, "Casa"), ["id:b", "id:a"]);
    let lists = to.store.playlists().unwrap();
    let casa = lists.iter().find(|p| p.name.as_str() == "Casa").unwrap();
    assert_eq!(casa.user_agent.as_deref(), Some("agent"));
    assert_eq!(
        to.secrets
            .get(SecretId::Playlist(casa.id))
            .unwrap()
            .unwrap()
            .expose(),
        "http://user:secret@a.test/list"
    );
    assert!(to.store.hidden_groups(casa.id).unwrap().contains("cine"));
    assert_eq!(to.store.history(casa.id).unwrap().len(), 1);
    assert_eq!(to.store.settings().unwrap().language, Language::En);
    let archivo = lists.iter().find(|p| p.name.as_str() == "Archivo").unwrap();
    let StoredSource::ImportedFile { stored, .. } = &archivo.source else {
        panic!("its own copy");
    };
    assert_eq!(
        std::fs::read(stored).unwrap(),
        b"#EXTM3U\n#EXTINF:-1,Uno\nhttp://a.test/1\n"
    );
}

#[test]
fn combining_keeps_what_is_here_and_recovers_what_was_deleted() {
    let from = sample();
    let file = export(&from);
    // The same device goes on: deletes a favorite and a list, and adds others.
    let casa = from
        .store
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.name.as_str() == "Casa")
        .unwrap()
        .id;
    favorite(&from, casa, &["id:a", "id:new"]);
    let other = add_url(&from, "Nueva", "http://a.test/new");
    favorite(&from, other, &["id:x"]);
    let archivo = from
        .store
        .playlists()
        .unwrap()
        .into_iter()
        .find(|p| p.name.as_str() == "Archivo")
        .unwrap()
        .id;
    from.store.delete_playlist(archivo).unwrap();
    let mut settings = from.store.settings().unwrap();
    settings.language = Language::Es;
    from.store.save_settings(&settings).unwrap();

    import(&from, &file, ImportMode::Combine).unwrap();
    assert_eq!(names(&from), ["Archivo", "Casa", "Nueva"]);
    let mut favorites = favorites_of(&from, "Casa");
    favorites.sort();
    assert_eq!(favorites, ["id:a", "id:b", "id:new"]);
    assert_eq!(favorites_of(&from, "Nueva"), ["id:x"]);
    assert_eq!(
        from.store.settings().unwrap().language,
        Language::Es,
        "the current settings"
    );

    // Importing again changes nothing.
    let before = names(&from);
    import(&from, &file, ImportMode::Combine).unwrap();
    assert_eq!(names(&from), before);
}

#[test]
fn a_list_known_under_another_identifier_is_not_doubled() {
    let from = sample();
    let file = export(&from);
    let to = device();
    let id = add_url(&to, "Mi casa", "http://user:secret@a.test/list");
    favorite(&to, id, &["id:z"]);
    import(&to, &file, ImportMode::Combine).unwrap();
    assert_eq!(names(&to).len(), 2);
}

#[test]
fn replacing_drops_what_the_copy_does_not_have() {
    let from = sample();
    let file = export(&from);
    let to = device();
    add_url(&to, "Sobra", "http://a.test/extra");
    import(&to, &file, ImportMode::Replace).unwrap();
    assert_eq!(names(&to), ["Archivo", "Casa"]);
}

#[test]
fn what_is_not_a_backup_or_does_not_open_changes_nothing() {
    let from = sample();
    let file = export(&from);
    let to = device();
    add_url(&to, "Mia", "http://a.test/mine");
    let unchanged = |result: Result<(), BackupError>, wanted: BackupError| {
        assert_eq!(result.unwrap_err(), wanted);
        assert_eq!(names(&to), ["Mia"]);
    };
    assert_eq!(
        check_header(&mut Cursor::new(b"#EXTM3U\n")).unwrap_err(),
        BackupError::NotABackup
    );
    unchanged(
        import(&to, b"not a backup at all", ImportMode::Replace),
        BackupError::NotABackup,
    );
    let mut newer = file.clone();
    newer[8] = 2;
    unchanged(
        import(&to, &newer, ImportMode::Replace),
        BackupError::NewerFormat,
    );
    let wrong = to.backups.open(&mut Cursor::new(&file), "otra contraseña");
    unchanged(wrong.map(drop), BackupError::WrongPasswordOrDamaged);
    // A huge Argon2 memory is refused before being asked for.
    let mut greedy = file.clone();
    greedy[10..14].copy_from_slice(&u32::MAX.to_le_bytes());
    unchanged(
        import(&to, &greedy, ImportMode::Replace),
        BackupError::WrongPasswordOrDamaged,
    );
    // 20 damaged or cut files: none changes anything.
    for i in 0..10 {
        let cut = file.len() * i / 10;
        assert!(import(&to, &file[..cut], ImportMode::Replace).is_err());
        let mut damaged = file.clone();
        let at = 8 + (file.len() - 9) * i / 10;
        damaged[at] ^= 0x40;
        assert!(import(&to, &damaged, ImportMode::Replace).is_err(), "{at}");
    }
    assert_eq!(names(&to), ["Mia"]);
}

#[test]
fn blocks_cannot_be_cut_repeated_or_swapped() {
    let d = device();
    // Content that does not compress, over two blocks of 1 MiB.
    let mut noise = vec![0; 2_500_000];
    let mut x = 1u32;
    for byte in &mut noise {
        x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        *byte = (x >> 16) as u8;
    }
    add_file(&d, "Grande", &noise);
    let file = export(&d);
    let header = 8 + 2 + 12 + 16 + 7;
    let block = (1 << 20) + 16;
    assert!(file.len() > header + 2 * block);
    let part = |n: usize| &file[header + n * block..header + (n + 1) * block];
    let to = device();
    for broken in [
        [
            &file[..header],
            part(1),
            part(0),
            &file[header + 2 * block..],
        ]
        .concat(),
        [&file[..header], part(0), part(0), &file[header + block..]].concat(),
        file[..header + 2 * block].to_vec(),
    ] {
        assert_eq!(
            import(&to, &broken, ImportMode::Replace).unwrap_err(),
            BackupError::WrongPasswordOrDamaged
        );
    }
    import(&to, &file, ImportMode::Replace).unwrap();
}

#[test]
fn the_password_is_at_least_eight_characters_however_it_is_typed() {
    let d = sample();
    let mut out = Vec::new();
    assert_eq!(
        d.backups
            .export("corta12", "E", "0.5.0", &mut out)
            .unwrap_err(),
        BackupError::WeakPassword
    );
    assert!(out.is_empty());
    d.backups
        .export("contrase\u{f1}a", "E", "0.5.0", &mut out)
        .unwrap();
    // The same word with the accent apart, as another system may give it.
    d.backups
        .open(&mut Cursor::new(&out), "contrasen\u{303}a")
        .unwrap();
}

/// Format 1 is read for ever (FR-051).
#[test]
fn the_example_of_format_1_is_still_read() {
    let file = include_bytes!("fixtures/backup-v1.tolocha");
    let d = device();
    import(&d, file, ImportMode::Replace).unwrap();
    assert_eq!(names(&d), ["Archivo", "Casa"]);
    assert_eq!(favorites_of(&d, "Casa"), ["id:b", "id:a"]);
}

/// `cargo test -p tolocha-store --test backup -- --ignored` writes the example again; only
/// when a new format is added.
#[test]
#[ignore = "writes a fixture"]
fn write_the_example() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/backup-v1.tolocha"
    );
    std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
    std::fs::write(path, export(&sample())).unwrap();
}

/// Sparse files: the sizes are real, the disk is not used.
fn add_big(d: &Device, name: &str, length: u64) {
    add_file(d, name, b"");
    std::fs::File::options()
        .write(true)
        .open(d.store.dir().join(format!("{name}.m3u")))
        .unwrap()
        .set_len(length)
        .unwrap();
}

#[test]
fn a_file_list_over_64_mb_goes_without_its_content() {
    let d = device();
    add_big(&d, "Enorme", (64 << 20) + 1);
    let mut out = Vec::new();
    let report = d.backups.export(PASSWORD, "E", "0.5.0", &mut out).unwrap();
    assert_eq!(report.without_content, ["Enorme"]);
    assert!(out.len() < 1 << 20);
    let to = device();
    let opened = to.backups.open(&mut Cursor::new(&out), PASSWORD).unwrap();
    assert_eq!(opened.summary().without_content, ["Enorme"]);
}

#[test]
fn a_copy_over_1_gb_is_not_made() {
    let d = device();
    for i in 0..17 {
        add_big(&d, &format!("L{i}"), 64 << 20);
    }
    let mut out = Vec::new();
    assert_eq!(
        d.backups
            .export(PASSWORD, "E", "0.5.0", &mut out)
            .unwrap_err(),
        BackupError::TooLarge
    );
    assert!(out.is_empty());
}

#[test]
fn if_the_secret_store_fails_nothing_is_imported() {
    let file = export(&sample());
    let store = SqliteStore::open(&common::temp_dir(), None).unwrap();
    let secrets = Arc::new(MemSecretStore::failing(SecretBackend::System));
    let changes = SqliteChanges::new(store.clone(), secrets);
    let backups = Backups::new(store.clone(), changes);
    let opened = backups.open(&mut Cursor::new(&file), PASSWORD).unwrap();
    assert!(backups.apply(opened, ImportMode::Replace).is_err());
    assert!(store.playlists().unwrap().is_empty());
}

/// Who is in the group is not part of a copy: replacing leaves it as it was.
#[test]
fn replacing_keeps_the_members_of_the_group() {
    use tolocha_core::ports::ChangeLog;
    use tolocha_core::sync::clock::Stamp;
    use tolocha_core::sync::item::{Item, Kind, ListUid};

    let file = export(&sample());
    let to = device();
    let changes = SqliteChanges::new(to.store.clone(), to.secrets.clone());
    let member = Item {
        list: ListUid::NONE,
        kind: Kind::Member,
        key: format!("{}:{}", "ab".repeat(16), "cd".repeat(32)),
        stamp: Stamp {
            ms: 5,
            counter: 0,
            device: changes.device().unwrap(),
        },
        deleted: false,
        value: serde_json::json!({"public_key": "cd".repeat(32), "name": "x", "platform": "x", "version": "x"}),
    };
    changes.apply(vec![member.clone()]).unwrap();
    import(&to, &file, ImportMode::Replace).unwrap();
    assert_eq!(changes.members().unwrap(), [member]);
}
