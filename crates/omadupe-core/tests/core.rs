use omadupe_core::*;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("omadupe-test-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn write(p: &PathBuf, data: &[u8]) {
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, data).unwrap();
}

#[test]
fn sha256_known_vector() {
    let d = tmpdir("hash");
    let f = d.join("abc.txt");
    write(&f, b"abc");
    assert_eq!(
        hash_file(&f).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let empty = d.join("empty.bin");
    write(&empty, b"");
    assert_eq!(
        hash_file(&empty).unwrap(),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
}

#[test]
fn hash_duplicates_and_wasted() {
    let d = tmpdir("dupes");
    write(&d.join("a/photo.jpg"), b"same-content-1234");
    write(&d.join("b/copy.jpg"), b"same-content-1234");
    write(&d.join("b/other.jpg"), b"different-content!");
    write(&d.join("unique.txt"), b"only one");
    let cancel = AtomicBool::new(false);
    let (entries, errors) = collect(&[d.to_string_lossy().into_owned()], true, &cancel, &|_| {});
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(entries.len(), 4);
    let r = find_duplicates(entries, ScanMode::Hash, &cancel, &|_| {});
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.groups[0].files.len(), 2);
    assert_eq!(r.duplicate_files, 1);
    assert_eq!(r.wasted_bytes, 17);
    assert!(!r.cancelled);
}

#[test]
fn name_mode_groups_same_name() {
    let d = tmpdir("names");
    write(&d.join("x/report.pdf"), b"one");
    write(&d.join("y/REPORT.pdf"), b"two-two");
    write(&d.join("y/other.pdf"), b"three");
    let cancel = AtomicBool::new(false);
    let (entries, _) = collect(&[d.to_string_lossy().into_owned()], true, &cancel, &|_| {});
    let r = find_duplicates(entries, ScanMode::Name, &cancel, &|_| {});
    assert_eq!(r.groups.len(), 1);
    assert_eq!(r.groups[0].key, "report.pdf");
    assert_eq!(r.groups[0].files.len(), 2);
}

#[test]
fn auto_select_rules() {
    let files = vec![
        FileEntry {
            path: "/very/long/path/to/file.txt".into(),
            name: "file.txt".into(),
            size: 10,
            modified: 100,
        },
        FileEntry {
            path: "/a/file.txt".into(),
            name: "file.txt".into(),
            size: 10,
            modified: 300,
        },
        FileEntry {
            path: "/mid/file.txt".into(),
            name: "file.txt".into(),
            size: 10,
            modified: 200,
        },
    ];
    assert_eq!(keep_index(&files, KeepRule::Oldest), 0);
    assert_eq!(keep_index(&files, KeepRule::Newest), 1);
    assert_eq!(keep_index(&files, KeepRule::ShortestPath), 1);
    let groups = vec![DupeGroup {
        id: 0,
        key: "k".into(),
        size: 10,
        files,
        wasted: 20,
    }];
    let sel = auto_select(&groups, KeepRule::Oldest);
    assert_eq!(sel.len(), 2);
    assert!(!sel.contains(&"/very/long/path/to/file.txt".to_string()));
}

#[test]
fn trash_and_move() {
    let d = tmpdir("ops");
    // Isolate trash fallback dir.
    std::env::set_var("XDG_DATA_HOME", d.join("xdg"));
    let victim = d.join("victim.txt");
    write(&victim, b"bye");
    let cancel = AtomicBool::new(false);
    let r = trash_files(&[victim.to_string_lossy().into_owned()], &cancel, &|_| {});
    assert_eq!(r.done, 1);
    assert_eq!(r.freed_bytes, 3);
    assert!(!victim.exists());

    let src = d.join("keep.txt");
    write(&src, b"move-me");
    let dest = d.join("dest");
    let r = move_files(
        &[src.to_string_lossy().into_owned()],
        &dest.to_string_lossy(),
        &cancel,
        &|_| {},
    );
    assert_eq!(r.done, 1);
    assert!(dest.join("keep.txt").exists());
    assert!(!src.exists());

    // Collision gets a unique name, original kept.
    let src2 = d.join("keep.txt");
    write(&src2, b"second");
    let r = move_files(
        &[src2.to_string_lossy().into_owned()],
        &dest.to_string_lossy(),
        &cancel,
        &|_| {},
    );
    assert_eq!(r.done, 1);
    assert!(dest.join("keep (2).txt").exists());
}

#[test]
fn cancel_stops_scan() {
    let d = tmpdir("cancel");
    for i in 0..20 {
        write(&d.join(format!("f{i}.bin")), b"0123456789");
    }
    let cancel = AtomicBool::new(true);
    let (entries, _) = collect(&[d.to_string_lossy().into_owned()], true, &cancel, &|_| {});
    let r = find_duplicates(entries, ScanMode::Hash, &cancel, &|_| {});
    assert!(r.cancelled);
}
