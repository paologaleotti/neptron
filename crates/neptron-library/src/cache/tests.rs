use super::format::encode as encode_raw;
use super::*;
use crate::disc::M3U_MAX_DISCS;
use crate::folders::{FolderStamp, Mtime};
use crate::index::{Game, MAX_TEXT_BYTES, Marks, SystemGames};
use crate::test_dir::TestDir;

fn catalog() -> Catalog {
    Catalog::builtin().expect("the built-in definitions are valid")
}

fn decode(bytes: &[u8]) -> Result<Index, CacheError> {
    super::decode(bytes, &catalog())
}

fn sample() -> Index {
    let games = |system: &str, names: &[&str]| {
        SystemGames::new(
            system.to_owned(),
            names
                .iter()
                .enumerate()
                .map(|(i, n)| {
                    Game::new((*n).to_owned(), format!("{system}/{n}.rom"))
                        .with_size(1_000 + i as u64)
                })
                .collect(),
        )
    };
    let stamp = |path: &str, mtime| FolderStamp {
        path: path.to_owned(),
        mtime,
    };
    let vertical = Marks {
        vertical: true,
        not_working: true,
        unknown_set: false,
    };
    let unknown = Marks {
        unknown_set: true,
        ..Marks::default()
    };
    let arcade = SystemGames::new(
        "arcade".to_owned(),
        vec![
            Game::new("Star Patrol".to_owned(), "arcade/starpat.zip".to_owned())
                .with_details("World".to_owned())
                .with_marks(vertical),
            Game::new("Star Patrol".to_owned(), "arcade/starpatj.zip".to_owned())
                .with_parent(Some("starpat".to_owned()))
                .with_details("Japan".to_owned()),
            Game::new("oddname".to_owned(), "arcade/oddname.zip".to_owned()).with_marks(unknown),
        ],
    );
    Index::from_systems(vec![
        games("nes", &["Contra", "Mega Man 2", "Écran"]),
        games("megadrive", &["Sonic", "Gunstar Heroes"]),
        arcade,
    ])
    .with_folders(vec![
        stamp(
            "nes",
            Some(Mtime {
                secs: 1_700_000_000,
                nanos: 5,
            }),
        ),
        stamp("nes/usa", None),
        stamp(
            "megadrive",
            Some(Mtime {
                secs: -3,
                nanos: 999_999_999,
            }),
        ),
    ])
}

/// A small xorshift generator, so the random tests repeat exactly.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Replaces the payload of a cache file and writes a new length and
/// checksum, so the bytes pass the header checks and reach the parser.
fn with_payload(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&MAGIC);
    out.extend_from_slice(&CACHE_VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&super::crc32::crc32(payload).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

#[test]
fn round_trip_keeps_the_index() {
    let index = sample();
    assert_eq!(decode(&encode(&index)).expect("a valid cache"), index);
    assert_eq!(
        decode(&encode(&Index::new())).expect("a valid cache"),
        Index::new()
    );
}

#[test]
fn header_has_the_documented_layout() {
    let bytes = encode(&sample());
    assert_eq!(&bytes[..8], b"NEPTRIDX");
    assert_eq!(bytes[8..12], 4u32.to_le_bytes());
    assert_eq!(
        bytes[12..20],
        ((bytes.len() - HEADER_BYTES) as u64).to_le_bytes()
    );
    assert_eq!(bytes, encode_raw(&sample()));
}

#[test]
fn every_truncation_is_rejected() {
    let bytes = encode(&sample());
    for len in 0..bytes.len() {
        let err = decode(&bytes[..len]).expect_err("a truncated cache");
        if len < HEADER_BYTES {
            assert!(matches!(err, CacheError::Truncated { .. }), "{len}: {err}");
        } else {
            assert!(matches!(err, CacheError::Length { .. }), "{len}: {err}");
        }
    }
}

#[test]
fn every_single_bit_flip_is_rejected() {
    let bytes = encode(&sample());
    for i in 0..bytes.len() {
        for bit in 0..8 {
            let mut damaged = bytes.clone();
            damaged[i] ^= 1 << bit;
            assert!(decode(&damaged).is_err(), "byte {i} bit {bit}");
        }
    }
}

#[test]
fn version_mismatch_is_rejected() {
    let mut bytes = encode(&sample());
    bytes[8..12].copy_from_slice(&3u32.to_le_bytes());
    let err = decode(&bytes).expect_err("another version");
    assert!(matches!(
        err,
        CacheError::Version {
            found: 3,
            expected: 4
        }
    ));
}

#[test]
fn trailing_bytes_are_rejected() {
    let mut bytes = encode(&sample());
    bytes.push(0);
    assert!(matches!(decode(&bytes), Err(CacheError::Length { .. })));
    let mut payload = encode(&sample())[HEADER_BYTES..].to_vec();
    payload.push(0);
    assert!(matches!(
        decode(&with_payload(&payload)),
        Err(CacheError::Malformed {
            what: "trailing bytes",
            ..
        })
    ));
}

#[test]
fn random_bytes_never_panic() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    for _ in 0..2_000 {
        let len = rng.below(200);
        let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        assert!(decode(&bytes).is_err());
        // The same bytes behind a valid header reach the parser. Ok or Err
        // are both correct; the test is that the call returns.
        let _ = decode(&with_payload(&bytes));
    }
}

#[test]
fn damaged_payload_with_a_valid_checksum_never_panics() {
    let payload = encode(&sample())[HEADER_BYTES..].to_vec();
    let mut rng = Rng(42);
    for i in 0..payload.len() {
        for value in [0x00, 0xFF, 0x7F, 0x80, rng.next() as u8] {
            let mut damaged = payload.clone();
            damaged[i] = value;
            // Ok or Err are both correct here; the test is that it returns.
            if let Ok(index) = decode(&with_payload(&damaged)) {
                assert!(all_games(&index) <= all_games(&sample()) + 1);
            }
        }
    }
    for len in 0..payload.len() {
        assert!(decode(&with_payload(&payload[..len])).is_err(), "{len}");
    }
}

/// The games of every system, folded clones too.
fn all_games(index: &Index) -> usize {
    index.systems().iter().map(|s| s.all().count()).sum()
}

#[test]
fn the_arcade_fields_and_the_folding_survive_the_cache() {
    let index = decode(&encode(&sample())).expect("a valid cache");
    let arcade = index.system("arcade").expect("arcade");
    assert_eq!(arcade.len(), 2, "the clone is folded");
    let versions = arcade.versions("starpat");
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].parent(), Some("starpat"));
    assert_eq!(versions[0].details(), "Japan");
    let parent = &arcade.games()[1];
    assert_eq!(parent.path(), "arcade/starpat.zip");
    assert!(parent.marks().vertical && parent.marks().not_working);
    assert!(arcade.games()[0].marks().unknown_set);
}

#[test]
fn an_unknown_mark_bit_is_rejected() {
    let mut payload = one_game("nes", "a", "nes/a.nes");
    let marks_at = payload.len() - 4 - 4 - 1;
    for bit in 3..8 {
        payload[marks_at] = 1 << bit;
        let err = decode(&with_payload(&payload)).expect_err("an unknown bit");
        assert!(
            matches!(
                err,
                CacheError::Malformed {
                    what: "game marks",
                    ..
                }
            ),
            "{err}"
        );
    }
    payload[marks_at] = 0b111;
    assert!(decode(&with_payload(&payload)).is_ok());
}

#[test]
fn huge_counts_are_rejected_before_allocation() {
    let mut payload = u32::MAX.to_le_bytes().to_vec();
    assert!(matches!(
        decode(&with_payload(&payload)),
        Err(CacheError::Malformed {
            what: "system count",
            ..
        })
    ));
    payload = 1u32.to_le_bytes().to_vec();
    payload.extend_from_slice(&3u32.to_le_bytes());
    payload.extend_from_slice(b"nes");
    payload.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(
        decode(&with_payload(&payload)),
        Err(CacheError::Malformed {
            what: "game count",
            ..
        })
    ));
}

fn system_entry(id: &[u8]) -> Vec<u8> {
    let mut p = (id.len() as u32).to_le_bytes().to_vec();
    p.extend_from_slice(id);
    p.extend_from_slice(&0u32.to_le_bytes());
    p
}

fn systems_payload(entries: &[&[u8]]) -> Vec<u8> {
    let mut p = (entries.len() as u32).to_le_bytes().to_vec();
    for id in entries {
        p.extend_from_slice(&system_entry(id));
    }
    p.extend_from_slice(&0u32.to_le_bytes());
    p
}

#[test]
fn bad_system_ids_are_rejected() {
    for entries in [&[&b"\xff\xfe"[..]][..], &[b"nes", b"nes"]] {
        let err = decode(&with_payload(&systems_payload(entries))).expect_err("a bad id");
        assert!(
            matches!(
                err,
                CacheError::Malformed {
                    what: "system id",
                    ..
                }
            ),
            "{entries:?}: {err}"
        );
    }
    for id in [&b""[..], b"saturn", b"NES"] {
        let err = decode(&with_payload(&systems_payload(&[id]))).expect_err("an unknown id");
        assert!(matches!(err, CacheError::UnknownSystem { .. }), "{err}");
    }
    assert!(decode(&with_payload(&systems_payload(&[b"nes", b"snes"]))).is_ok());
}

#[test]
fn more_systems_than_the_catalog_are_refused_by_the_count() {
    // 40,000 distinct empty systems: a valid checksum, and a quadratic
    // duplicate check would take seconds. The count check refuses the
    // file before the first id is read.
    let ids: Vec<Vec<u8>> = (0..40_000).map(|i| format!("s{i}").into_bytes()).collect();
    let refs: Vec<&[u8]> = ids.iter().map(Vec::as_slice).collect();
    let err = decode(&with_payload(&systems_payload(&refs))).expect_err("too many systems");
    assert!(
        matches!(err, CacheError::Malformed { what: "system count", offset } if offset == HEADER_BYTES + 4),
        "{err}"
    );
    let catalog = catalog();
    let mut one_more: Vec<&[u8]> = catalog
        .systems()
        .iter()
        .map(|s| s.folder.as_bytes())
        .collect();
    one_more.push(b"nes");
    let err = decode(&with_payload(&systems_payload(&one_more)))
        .expect_err("one system more than the catalog");
    assert!(
        matches!(
            err,
            CacheError::Malformed {
                what: "system count",
                ..
            }
        ),
        "{err}"
    );
}

fn one_game(system: &str, name: &str, path: &str) -> Vec<u8> {
    let mut p = 1u32.to_le_bytes().to_vec();
    let put = |p: &mut Vec<u8>, text: &str| {
        p.extend_from_slice(&(text.len() as u32).to_le_bytes());
        p.extend_from_slice(text.as_bytes());
    };
    put(&mut p, system);
    p.extend_from_slice(&1u32.to_le_bytes());
    put(&mut p, name);
    put(&mut p, path);
    p.extend_from_slice(&7u64.to_le_bytes());
    put(&mut p, "");
    put(&mut p, "");
    p.push(0);
    p.extend_from_slice(&0u32.to_le_bytes());
    p.extend_from_slice(&0u32.to_le_bytes());
    p
}

#[test]
fn game_paths_must_stay_inside_the_system_folder() {
    let err = decode(&with_payload(&one_game("nes", "abcd", ""))).expect_err("empty path");
    assert!(
        matches!(
            err,
            CacheError::Malformed {
                what: "game path",
                ..
            }
        ),
        "{err}"
    );
    for path in [
        "/nes/a.nes",
        "/etc/passwd",
        "nes",
        "nes/",
        "nes//a.nes",
        "nes/../a.nes",
        "nes/sub/../../../a.nes",
        "nes/./a.nes",
        "../nes/a.nes",
        "snes/a.nes",
        "nes/a\0.nes",
    ] {
        let err = decode(&with_payload(&one_game("nes", "a", path))).expect_err(path);
        assert!(
            matches!(
                err,
                CacheError::Malformed {
                    what: "game path",
                    ..
                }
            ),
            "{path}: {err}"
        );
    }
    for (system, path) in [
        ("nes", "nes/a.nes"),
        ("nes", "NES/sub/a..b.nes"),
        ("megadrive", "genesis/a.md"),
    ] {
        assert!(
            decode(&with_payload(&one_game(system, "a", path))).is_ok(),
            "{path}"
        );
    }
}

#[test]
fn a_game_smaller_than_the_smallest_valid_game_is_refused_by_the_count() {
    let mut p = 1u32.to_le_bytes().to_vec();
    p.extend_from_slice(&3u32.to_le_bytes());
    p.extend_from_slice(b"nes");
    p.extend_from_slice(&1u32.to_le_bytes());
    p.extend_from_slice(&[0; 32]);
    let err = decode(&with_payload(&p)).expect_err("too short");
    assert!(
        matches!(
            err,
            CacheError::Malformed {
                what: "game count",
                ..
            }
        ),
        "{err}"
    );
}

/// A payload with no systems and the folder `path` with `trust`, `secs`
/// and `nanos`, after the folders of `before`.
fn folder_payload(before: &[&str], path: &str, trust: u8, secs: i64, nanos: u32) -> Vec<u8> {
    let mut p = 0u32.to_le_bytes().to_vec();
    p.extend_from_slice(&(before.len() as u32 + 1).to_le_bytes());
    let mut put = |path: &str, trust: u8, secs: i64, nanos: u32| {
        p.extend_from_slice(&(path.len() as u32).to_le_bytes());
        p.extend_from_slice(path.as_bytes());
        p.push(trust);
        p.extend_from_slice(&secs.to_le_bytes());
        p.extend_from_slice(&nanos.to_le_bytes());
    };
    for b in before {
        put(b, 1, 1, 0);
    }
    put(path, trust, secs, nanos);
    p
}

#[test]
fn folder_stamps_are_checked() {
    let malformed = |p: Vec<u8>, what: &str| {
        let err = decode(&with_payload(&p)).expect_err(what);
        assert!(
            matches!(err, CacheError::Malformed { what: w, .. } if w == what),
            "{what}: {err}"
        );
    };
    // An empty path makes the folder smaller than any valid folder.
    malformed(folder_payload(&[], "", 1, 1, 0), "folder count");
    for path in [
        "saturn", "nes/", "nes//a", "nes/..", "nes/.", "/nes", "nes/a\0",
    ] {
        malformed(folder_payload(&[], path, 1, 1, 0), "folder path");
    }
    malformed(folder_payload(&["nes"], "nes", 1, 1, 0), "folder path");
    malformed(folder_payload(&["nes/b"], "nes/a", 1, 1, 0), "folder path");
    malformed(folder_payload(&[], "nes", 2, 1, 0), "folder time");
    malformed(
        folder_payload(&[], "nes", 1, 1, 1_000_000_000),
        "folder time",
    );
    malformed(folder_payload(&[], "nes", 0, 1, 0), "folder time");
    let mut huge = 0u32.to_le_bytes().to_vec();
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    malformed(huge, "folder count");
    for (before, path) in [(&[][..], "NES"), (&["genesis"][..], "megadrive/a/b")] {
        let index = decode(&with_payload(&folder_payload(before, path, 1, -5, 7))).expect(path);
        assert_eq!(
            index.folder(path).and_then(|f| f.mtime),
            Some(Mtime { secs: -5, nanos: 7 })
        );
    }
    let index = decode(&with_payload(&folder_payload(&[], "nes", 0, 0, 0))).expect("untrusted");
    assert_eq!(index.folder("nes").map(|f| f.mtime), Some(None));
}

#[test]
fn empty_game_name_is_rejected() {
    let err = decode(&with_payload(&one_game("nes", "", "nes/.nes"))).expect_err("no name");
    assert!(
        matches!(
            err,
            CacheError::Malformed {
                what: "game name",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn over_long_string_is_rejected() {
    let long = vec![b'a'; MAX_TEXT_BYTES + 1];
    let err = decode(&with_payload(&systems_payload(&[&long]))).expect_err("a long id");
    assert!(
        matches!(
            err,
            CacheError::Malformed {
                what: "system id",
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn foreign_file_is_rejected() {
    let err = decode(b"PK\x03\x04 this is a zip file, not a cache").expect_err("foreign");
    assert!(matches!(err, CacheError::BadMagic));
}

#[test]
fn write_then_load_gives_the_index() {
    let dir = TestDir::new("cache");
    let path = dir.path().join("library.cache");
    write(&path, &sample()).expect("the cache is written");
    assert!(!dir.path().join("library.cache.tmp").exists());
    match load(&path, &catalog()) {
        CacheLoad::Loaded(index) => assert_eq!(index, sample()),
        other => panic!("expected a loaded cache, got {other:?}"),
    }
    write(&path, &Index::new()).expect("the cache is replaced");
    assert!(matches!(load(&path, &catalog()), CacheLoad::Loaded(i) if i.total() == 0));
}

#[test]
fn missing_file_is_missing() {
    let dir = TestDir::new("cache-missing");
    assert!(matches!(
        load(&dir.path().join("library.cache"), &catalog()),
        CacheLoad::Missing
    ));
}

#[test]
fn damaged_file_is_discarded_and_deleted() {
    let dir = TestDir::new("cache-damaged");
    let path = dir.path().join("library.cache");
    let mut bytes = encode(&sample());
    let last = bytes.len() - 1;
    bytes[last] ^= 0x55;
    fs::write(&path, &bytes).expect("write the damaged cache");
    assert!(matches!(
        load(&path, &catalog()),
        CacheLoad::Discarded(CacheError::Checksum { .. })
    ));
    assert!(!path.exists());
    assert!(matches!(load(&path, &catalog()), CacheLoad::Missing));
}

#[test]
fn old_version_is_discarded_and_deleted() {
    let dir = TestDir::new("cache-version");
    let path = dir.path().join("library.cache");
    let mut bytes = encode(&sample());
    bytes[8..12].copy_from_slice(&0u32.to_le_bytes());
    fs::write(&path, &bytes).expect("write the old cache");
    assert!(matches!(
        load(&path, &catalog()),
        CacheLoad::Discarded(CacheError::Version { found: 0, .. })
    ));
    assert!(!path.exists());
}

#[test]
fn unknown_system_is_discarded() {
    let dir = TestDir::new("cache-system");
    let path = dir.path().join("library.cache");
    let index = Index::from_systems(vec![SystemGames::new(
        "saturn".into(),
        vec![Game::new(
            "Ridge Racer".into(),
            "saturn/Ridge Racer.cue".into(),
        )],
    )]);
    write(&path, &index).expect("the cache is written");
    assert!(matches!(
        load(&path, &catalog()),
        CacheLoad::Discarded(CacheError::UnknownSystem { ref system }) if system == "saturn"
    ));
    assert!(!path.exists());
}

#[test]
fn write_into_a_missing_folder_fails_and_leaves_nothing() {
    let dir = TestDir::new("cache-nofolder");
    let path = dir.path().join("absent/library.cache");
    assert!(matches!(
        write(&path, &sample()),
        Err(CacheError::Io { .. })
    ));
    assert!(!dir.path().join("absent").exists());
}

#[cfg(unix)]
#[test]
fn write_does_not_follow_a_link_at_the_temporary_path() {
    let dir = TestDir::new("cache-link");
    let target = dir.path().join("precious.nes");
    fs::write(&target, b"ROM").expect("write the target");
    let path = dir.path().join("library.cache");
    std::os::unix::fs::symlink(&target, temp_path(&path)).expect("plant the link");

    write(&path, &sample()).expect("the cache is written");

    assert_eq!(fs::read(&target).expect("read the target"), b"ROM");
    assert!(!temp_path(&path).exists());
    assert!(matches!(load(&path, &catalog()), CacheLoad::Loaded(i) if i == sample()));
}

#[test]
fn index_larger_than_the_limit_is_not_written() {
    let dir = TestDir::new("cache-large");
    let path = dir.path().join("library.cache");
    let long = "x".repeat(MAX_TEXT_BYTES - 16);
    let per_game = 2 * long.len();
    let count = MAX_CACHE_BYTES as usize / per_game + 1;
    let games = (0..count)
        .map(|i| Game::new(format!("{long}{i}"), format!("nes/{long}{i}")))
        .collect();
    let index = Index::from_systems(vec![SystemGames::new("nes".into(), games)]);
    assert!(matches!(
        write(&path, &index),
        Err(CacheError::TooLarge { .. })
    ));
    assert!(!path.exists());
}

#[test]
fn temp_path_is_next_to_the_file() {
    assert_eq!(
        temp_path(Path::new("/state/cache/library.cache")),
        Path::new("/state/cache/library.cache.tmp")
    );
}

#[test]
fn ten_thousand_games_round_trip() {
    let games = (0..10_000)
        .map(|i| {
            let name = format!("Game number {i:05} (USA)");
            Game::new(name.clone(), format!("snes/{name}.sfc")).with_size(i)
        })
        .collect();
    let index = Index::from_systems(vec![SystemGames::new("snes".into(), games)]);
    let t = std::time::Instant::now();
    let bytes = encode(&index);
    let encoded = t.elapsed();
    let t = std::time::Instant::now();
    let decoded = decode(&bytes).expect("a valid cache");
    let decoded_in = t.elapsed();
    eprintln!(
        "10,000-game cache: {} bytes, encode {encoded:?}, decode {decoded_in:?}",
        bytes.len()
    );
    assert_eq!(decoded, index);
}

fn disc_game(discs: &[&str]) -> Vec<u8> {
    let mut p = one_game("nes", "a", "nes/a.nes");
    // The game ends with its marks, its disc count and the folder count.
    p.truncate(p.len() - 8);
    p.extend_from_slice(&(discs.len() as u32).to_le_bytes());
    for disc in discs {
        p.extend_from_slice(&(disc.len() as u32).to_le_bytes());
        p.extend_from_slice(disc.as_bytes());
    }
    p.extend_from_slice(&0u32.to_le_bytes());
    p
}

#[test]
fn the_discs_of_a_list_survive_the_cache_and_the_groups_are_made_again() {
    let games = vec![
        Game::new("Quest".into(), "nes/Quest.m3u".into()).with_discs(vec![
            "nes/q/Quest (Disc 1).chd".into(),
            "nes/q/b.cue".into(),
        ]),
        Game::new("Quest (Disc 1)".into(), "nes/q/Quest (Disc 1).chd".into()),
        Game::new("Saga (Disc 1)".into(), "nes/Saga (Disc 1).cue".into()),
        Game::new("Saga (Disc 2)".into(), "nes/Saga (Disc 2).cue".into()),
    ];
    let index = Index::from_systems(vec![SystemGames::new("nes".into(), games)]);
    let decoded = decode(&encode(&index)).expect("a valid cache");
    assert_eq!(decoded, index);
    let nes = decoded.system("nes").unwrap();
    let names: Vec<&str> = nes.games().iter().map(Game::name).collect();
    assert_eq!(names, ["Quest", "Saga"]);
    assert_eq!(nes.hidden().len(), 3);
    assert_eq!(nes.all().count(), 4, "the group entry is no file");
}

#[test]
fn a_bad_disc_count_or_path_is_rejected() {
    assert!(decode(&with_payload(&disc_game(&["nes/x/y.chd"]))).is_ok());
    for path in ["", "/nes/a.chd", "nes/../a.chd", "snes/a.chd", "nes"] {
        let err = decode(&with_payload(&disc_game(&[path]))).expect_err(path);
        assert!(
            matches!(
                err,
                CacheError::Malformed {
                    what: "disc path",
                    ..
                }
            ),
            "{path}: {err}"
        );
    }
    let many = vec!["nes/a.chd"; M3U_MAX_DISCS + 1];
    let err = decode(&with_payload(&disc_game(&many))).expect_err("too many discs");
    assert!(
        matches!(
            err,
            CacheError::Malformed {
                what: "disc count",
                ..
            }
        ),
        "{err}"
    );
}
