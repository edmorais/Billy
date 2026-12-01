//! Tests for scanning, including the guarantee that Billy never changes a library folder.

use billy_lib::db::{self, browse, libraries, marks};
use billy_lib::scan::{fingerprint::fingerprint, scan_root};
use rusqlite::Connection;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;
use tempfile::TempDir;

/// Writes a small fake PDF. The scanner does not parse PDFs, so the content only needs to differ.
fn write_pdf(path: &Path, label: &str, size: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut bytes = format!("%PDF-1.7\n% {label}\n").into_bytes();
    bytes.resize(size.max(bytes.len()), b'x');
    bytes.extend_from_slice(format!("\n% end {label}\n%%EOF\n").as_bytes());
    fs::write(path, bytes).unwrap();
}

/// Builds this tree under `dir`:
///
/// ```text
/// Books/a.pdf
/// Books/notes.txt            not a PDF
/// Books/~$lock.pdf           Office lock file, ignored
/// Books/.cache/hidden.pdf    dot folder, ignored
/// Books/Sub/b.PDF            upper-case extension
/// Books/Sub/Deep/big.pdf     larger than the fingerprint chunks
/// ```
fn make_tree(dir: &Path) -> PathBuf {
    let books = dir.join("Books");
    write_pdf(&books.join("a.pdf"), "a", 1_000);
    fs::write(books.join("notes.txt"), "not a pdf").unwrap();
    write_pdf(&books.join("~$lock.pdf"), "lock", 100);
    write_pdf(&books.join(".cache").join("hidden.pdf"), "hidden", 100);
    write_pdf(&books.join("Sub").join("b.PDF"), "b", 5_000);
    write_pdf(&books.join("Sub").join("Deep").join("big.pdf"), "big", 300_000);
    billy_lib::fs_guard::canonical_dir(&books).unwrap()
}

/// Everything about a folder tree that a write could change: each item's kind, size,
/// modification time and full content hash.
///
/// Metadata is read from each item itself. On Windows, the copy in the parent folder's listing
/// (which `DirEntry::metadata` returns) is updated lazily and can show stale folder times.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (bool, u64, u128, u64)> {
    let mut map = BTreeMap::new();
    for entry in walkdir::WalkDir::new(dir) {
        let entry = entry.unwrap();
        let meta = fs::metadata(entry.path()).unwrap();
        let mtime = meta.modified().unwrap().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let hash = if meta.is_file() {
            xxhash_rust::xxh3::xxh3_64(&fs::read(entry.path()).unwrap())
        } else {
            0
        };
        map.insert(entry.path().to_path_buf(), (meta.is_dir(), meta.len(), mtime, hash));
    }
    map
}

struct Setup {
    _dirs: (TempDir, TempDir),
    conn: Connection,
    books: PathBuf,
}

/// A library tree and a database in two separate temporary folders.
fn setup() -> Setup {
    let tree = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let books = make_tree(tree.path());
    let conn = db::open(&data.path().join("billy.db")).unwrap();
    Setup { _dirs: (tree, data), conn, books }
}

fn add_and_scan(conn: &mut Connection, library_id: i64, path: &Path) -> i64 {
    let root = libraries::insert_root(conn, library_id, &path.to_string_lossy()).unwrap();
    scan_root(conn, root.id, &mut |_| {}).unwrap();
    root.id
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn scanning_never_changes_the_library_folder() {
    let mut s = setup();
    let before = snapshot(&s.books);

    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root_id = add_and_scan(&mut s.conn, library.id, &s.books);
    scan_root(&mut s.conn, root_id, &mut |_| {}).unwrap();
    let sub = add_and_scan(&mut s.conn, library.id, &s.books.join("Sub"));
    let removed = libraries::remove_root(&s.conn, sub).unwrap();
    for other in removed.overlapping_roots {
        scan_root(&mut s.conn, other, &mut |_| {}).unwrap();
    }
    libraries::purge_orphan_state(&s.conn, library.id).unwrap();

    assert_eq!(before, snapshot(&s.books), "the library folder changed");
}

#[test]
fn scan_imports_pdfs_and_skips_ignored_items() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root = libraries::insert_root(&s.conn, library.id, &s.books.to_string_lossy()).unwrap();

    let report = scan_root(&mut s.conn, root.id, &mut |_| {}).unwrap();

    assert_eq!(report.files, 3);
    assert_eq!(report.new_files, 3);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(libraries::get_root(&s.conn, root.id).unwrap().file_count, 3);

    let mut folders: Vec<String> = s
        .conn
        .prepare("SELECT rel_path FROM folders ORDER BY rel_path")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    folders.sort();
    let expected_deep = Path::new("Sub").join("Deep").to_string_lossy().to_string();
    assert_eq!(folders, vec![String::new(), "Sub".to_string(), expected_deep]);

    let big_in_deep: i64 = s
        .conn
        .query_row(
            "SELECT COUNT(*) FROM entries e JOIN folders f ON f.id = e.folder_id
             JOIN files x ON x.id = e.file_id
             WHERE f.name = 'Deep' AND x.path LIKE '%big.pdf'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(big_in_deep, 1);
}

#[test]
fn second_scan_adds_nothing_new() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root_id = add_and_scan(&mut s.conn, library.id, &s.books);

    let report = scan_root(&mut s.conn, root_id, &mut |_| {}).unwrap();

    assert_eq!(report.files, 3);
    assert_eq!(report.new_files, 0);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 3);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM entries"), 3);
}

#[test]
fn new_pdf_is_picked_up_by_next_scan() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root_id = add_and_scan(&mut s.conn, library.id, &s.books);

    write_pdf(&s.books.join("Sub").join("c.pdf"), "c", 2_000);
    let report = scan_root(&mut s.conn, root_id, &mut |_| {}).unwrap();

    assert_eq!(report.files, 4);
    assert_eq!(report.new_files, 1);
}

#[test]
fn overlapping_roots_do_not_duplicate_documents() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let outer = add_and_scan(&mut s.conn, library.id, &s.books);
    add_and_scan(&mut s.conn, library.id, &s.books.join("Sub"));
    assert_eq!(libraries::get_library(&s.conn, library.id).unwrap().document_count, 3);

    // Removing the outer root keeps the documents that the inner root also covers.
    let removed = libraries::remove_root(&s.conn, outer).unwrap();
    assert_eq!(removed.overlapping_roots.len(), 1);
    for other in removed.overlapping_roots {
        scan_root(&mut s.conn, other, &mut |_| {}).unwrap();
    }
    assert_eq!(libraries::get_library(&s.conn, library.id).unwrap().document_count, 2);
}

#[test]
fn outer_root_owns_documents_even_when_added_second() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let inner = add_and_scan(&mut s.conn, library.id, &s.books.join("Sub"));
    add_and_scan(&mut s.conn, library.id, &s.books);

    let owned_by_inner: i64 = s
        .conn
        .query_row("SELECT COUNT(*) FROM entries WHERE root_id = ?1", [inner], |r| r.get(0))
        .unwrap();
    assert_eq!(owned_by_inner, 0);
    assert_eq!(libraries::get_library(&s.conn, library.id).unwrap().document_count, 3);
}

#[test]
fn folder_tree_counts_and_hides_nested_roots() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let outer = add_and_scan(&mut s.conn, library.id, &s.books);
    let inner = add_and_scan(&mut s.conn, library.id, &s.books.join("Sub"));

    let tree = browse::folder_tree(&s.conn, library.id).unwrap();

    assert!(tree.iter().all(|n| n.root_id == outer), "nested root {inner} should be hidden");
    let by_name = |name: &str| tree.iter().find(|n| n.name == name).unwrap();
    let root = by_name("Books");
    assert_eq!((root.parent_id, root.count, root.total), (None, 1, 3));
    assert_eq!((by_name("Sub").count, by_name("Sub").total), (1, 2));
    assert_eq!((by_name("Deep").count, by_name("Deep").total), (1, 1));
    assert!(tree.iter().all(|n| n.name != ".cache"));
}

#[test]
fn list_documents_by_scope() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    add_and_scan(&mut s.conn, library.id, &s.books);
    let tree = browse::folder_tree(&s.conn, library.id).unwrap();
    let sub = tree.iter().find(|n| n.name == "Sub").unwrap().id;

    let names = |docs: Vec<browse::Document>| {
        let mut names: Vec<String> = docs.into_iter().map(|d| d.name).collect();
        names.sort();
        names
    };
    assert_eq!(names(browse::list_documents(&s.conn, library.id, None, false, false).unwrap()).len(), 3);
    assert_eq!(names(browse::list_documents(&s.conn, library.id, Some(sub), false, false).unwrap()), vec!["b.PDF"]);
    assert_eq!(
        names(browse::list_documents(&s.conn, library.id, Some(sub), true, false).unwrap()),
        vec!["b.PDF", "big.pdf"]
    );
}

#[test]
fn favorites_and_read_status_belong_to_each_library() {
    let mut s = setup();
    let one = libraries::create_library(&s.conn, "One").unwrap();
    let two = libraries::create_library(&s.conn, "Two").unwrap();
    add_and_scan(&mut s.conn, one.id, &s.books);
    add_and_scan(&mut s.conn, two.id, &s.books);
    let docs = browse::list_documents(&s.conn, one.id, None, false, false).unwrap();
    let big = docs.iter().find(|d| d.name == "big.pdf").unwrap().file_id;
    let a = docs.iter().find(|d| d.name == "a.pdf").unwrap().file_id;

    marks::set_favorite(&mut s.conn, one.id, &[big, a], true).unwrap();
    marks::set_read(&mut s.conn, one.id, &[a], true).unwrap();

    let in_one = browse::list_documents(&s.conn, one.id, None, false, false).unwrap();
    let in_two = browse::list_documents(&s.conn, two.id, None, false, false).unwrap();
    assert_eq!(in_one.iter().filter(|d| d.favorite).count(), 2);
    assert!(in_one.iter().find(|d| d.file_id == a).unwrap().read);
    assert!(in_two.iter().all(|d| !d.favorite && !d.read), "library Two is unaffected");

    // Favorites in a subfolder, with and without its subfolders.
    let tree = browse::folder_tree(&s.conn, one.id).unwrap();
    let sub = tree.iter().find(|n| n.name == "Sub").unwrap().id;
    assert_eq!(browse::list_documents(&s.conn, one.id, Some(sub), false, true).unwrap().len(), 0);
    assert_eq!(browse::list_documents(&s.conn, one.id, Some(sub), true, true).unwrap().len(), 1);
    assert_eq!(browse::list_documents(&s.conn, one.id, None, false, true).unwrap().len(), 2);

    marks::set_favorite(&mut s.conn, one.id, &[big], false).unwrap();
    marks::set_read(&mut s.conn, one.id, &[a], false).unwrap();
    let in_one = browse::list_documents(&s.conn, one.id, None, false, false).unwrap();
    assert_eq!(in_one.iter().filter(|d| d.favorite).count(), 1);
    assert!(!in_one.iter().find(|d| d.file_id == a).unwrap().read);
}

#[test]
fn marks_ignore_files_outside_the_library() {
    let mut s = setup();
    let one = libraries::create_library(&s.conn, "One").unwrap();
    let empty = libraries::create_library(&s.conn, "Empty").unwrap();
    add_and_scan(&mut s.conn, one.id, &s.books);
    let ids: Vec<i64> = browse::list_documents(&s.conn, one.id, None, false, false)
        .unwrap()
        .iter()
        .map(|d| d.file_id)
        .collect();

    marks::set_favorite(&mut s.conn, empty.id, &ids, true).unwrap();
    marks::set_read(&mut s.conn, empty.id, &ids, true).unwrap();

    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM favorites"), 0);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM read_state"), 0);
}

#[test]
fn folder_and_file_paths() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    add_and_scan(&mut s.conn, library.id, &s.books);
    let tree = browse::folder_tree(&s.conn, library.id).unwrap();
    let root = tree.iter().find(|n| n.parent_id.is_none()).unwrap().id;
    let deep = tree.iter().find(|n| n.name == "Deep").unwrap().id;
    assert_eq!(marks::folder_path(&s.conn, root).unwrap(), s.books);
    assert_eq!(marks::folder_path(&s.conn, deep).unwrap(), s.books.join("Sub").join("Deep"));
    let doc = &browse::list_documents(&s.conn, library.id, Some(deep), false, false).unwrap()[0];
    assert_eq!(marks::file_path(&s.conn, doc.file_id).unwrap(), s.books.join("Sub").join("Deep").join("big.pdf"));
}

#[test]
fn app_settings_round_trip() {
    let s = setup();
    assert_eq!(db::settings::get_all(&s.conn).unwrap(), serde_json::json!({}));
    let theme = serde_json::json!({ "appearance": "dark", "colorTheme": "sage", "typeTheme": "bookish" });
    db::settings::set(&s.conn, "theme", &theme).unwrap();
    db::settings::set(&s.conn, "theme", &theme).unwrap();
    assert_eq!(db::settings::get_all(&s.conn).unwrap(), serde_json::json!({ "theme": theme }));
}

#[test]
fn view_settings_round_trip() {
    let s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    assert_eq!(library.view_settings, serde_json::json!({}));
    let settings = serde_json::json!({ "view": "grid-m", "includeSubfolders": true });
    libraries::save_view_settings(&s.conn, library.id, &settings).unwrap();
    assert_eq!(libraries::get_library(&s.conn, library.id).unwrap().view_settings, settings);
}

#[test]
fn libraries_share_file_records() {
    let mut s = setup();
    let one = libraries::create_library(&s.conn, "One").unwrap();
    let two = libraries::create_library(&s.conn, "Two").unwrap();
    add_and_scan(&mut s.conn, one.id, &s.books);
    add_and_scan(&mut s.conn, two.id, &s.books);

    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 3);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM entries"), 6);
}

#[test]
fn same_folder_cannot_be_added_twice_to_a_library() {
    let s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let path = s.books.to_string_lossy().to_string();
    libraries::insert_root(&s.conn, library.id, &path).unwrap();
    assert!(libraries::insert_root(&s.conn, library.id, &path.to_uppercase()).is_err());
}

#[test]
fn removing_a_root_keeps_state_unless_purged() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root_id = add_and_scan(&mut s.conn, library.id, &s.books);
    s.conn
        .execute(
            "INSERT INTO favorites (library_id, file_id, pinned_at) SELECT ?1, id, 0 FROM files",
            [library.id],
        )
        .unwrap();

    libraries::remove_root(&s.conn, root_id).unwrap();
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM favorites"), 3);

    libraries::purge_orphan_state(&s.conn, library.id).unwrap();
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM favorites"), 0);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 3, "file records are kept");
}

#[test]
fn deleting_a_library_removes_its_records() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    add_and_scan(&mut s.conn, library.id, &s.books);

    libraries::delete_library(&s.conn, library.id).unwrap();

    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM roots"), 0);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM folders"), 0);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM entries"), 0);
}

#[test]
fn missing_root_is_marked_offline() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let gone = s.books.join("Gone");
    let root = libraries::insert_root(&s.conn, library.id, &gone.to_string_lossy()).unwrap();

    let report = scan_root(&mut s.conn, root.id, &mut |_| {}).unwrap();

    assert!(report.offline);
    assert_eq!(libraries::get_root(&s.conn, root.id).unwrap().status, "offline");
}

#[test]
fn fingerprint_follows_content_not_name() {
    let dir = TempDir::new().unwrap();
    let a = dir.path().join("a.pdf");
    let moved = dir.path().join("elsewhere").join("renamed.pdf");
    let other = dir.path().join("other.pdf");
    write_pdf(&a, "same", 300_000);
    write_pdf(&moved, "same", 300_000);
    write_pdf(&other, "different", 300_000);

    assert_eq!(fingerprint(&a).unwrap(), fingerprint(&moved).unwrap());
    assert_ne!(fingerprint(&a).unwrap(), fingerprint(&other).unwrap());
}

/// Times a first scan and a rescan of 5,000 PDFs in 50 folders.
/// Run with `cargo test --release -- --ignored --nocapture scan_speed`.
#[test]
#[ignore]
fn scan_speed() {
    let tree = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    for i in 0..5_000 {
        write_pdf(&tree.path().join(format!("shelf{:02}", i % 50)).join(format!("book{i}.pdf")), &i.to_string(), 150_000);
    }
    let mut conn = db::open(&data.path().join("billy.db")).unwrap();
    let library = libraries::create_library(&conn, "Speed").unwrap();
    let root = libraries::insert_root(&conn, library.id, &tree.path().to_string_lossy()).unwrap();

    let start = std::time::Instant::now();
    let first = scan_root(&mut conn, root.id, &mut |_| {}).unwrap();
    let first_time = start.elapsed();
    let start = std::time::Instant::now();
    scan_root(&mut conn, root.id, &mut |_| {}).unwrap();
    let rescan_time = start.elapsed();

    assert_eq!(first.files, 5_000);
    println!("first scan: {first_time:?}, rescan: {rescan_time:?}");
}

#[cfg(windows)]
#[test]
fn hidden_folders_are_skipped() {
    let mut s = setup();
    let secret = s.books.join("Secret");
    write_pdf(&secret.join("s.pdf"), "s", 100);
    let status = std::process::Command::new("attrib").arg("+h").arg(&secret).status().unwrap();
    assert!(status.success());

    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root = libraries::insert_root(&s.conn, library.id, &s.books.to_string_lossy()).unwrap();
    let report = scan_root(&mut s.conn, root.id, &mut |_| {}).unwrap();

    assert_eq!(report.files, 3);
}

#[test]
fn scan_finishes_while_another_connection_writes() {
    // The thumbnail worker writes to the database while a scan runs. A scan of more than one
    // batch used to stop with "database is locked" after its first batch.
    let tree = TempDir::new().unwrap();
    let data = TempDir::new().unwrap();
    let books = tree.path().join("Many");
    for i in 0..1_000 {
        write_pdf(&books.join(format!("Shelf {}", i / 100)).join(format!("{i}.pdf")), &i.to_string(), 200);
    }
    let books = billy_lib::fs_guard::canonical_dir(&books).unwrap();
    let db_path = data.path().join("billy.db");
    let mut conn = db::open(&db_path).unwrap();
    let library = libraries::create_library(&conn, "Many").unwrap();
    let root = libraries::insert_root(&conn, library.id, &books.to_string_lossy()).unwrap();

    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let writer = {
        let stop = stop.clone();
        let db_path = db_path.clone();
        std::thread::spawn(move || {
            let mut other = db::open(&db_path).unwrap();
            // Retry at once when the database is busy, so this writer gets in between batches.
            other.busy_handler(Some(|_| true)).unwrap();
            let mut writes = 0;
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                other
                    .execute("UPDATE files SET thumb_status = 'ok' WHERE id = (SELECT MAX(id) FROM files)", [])
                    .unwrap();
                writes += 1;
            }
            writes
        })
    };
    let report = scan_root(&mut conn, root.id, &mut |_| {});
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let writes = writer.join().unwrap();
    let report = report.unwrap();
    assert!(writes > 0);
    assert_eq!(report.files, 1_000);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM entries"), 1_000);
}

#[test]
fn write_transactions_wait_for_other_writers_instead_of_failing() {
    // A deferred transaction that reads, then writes after another connection wrote, fails at
    // once with "database is locked". `write_tx` takes the lock first, so the other writer waits.
    let data = TempDir::new().unwrap();
    let path = data.path().join("billy.db");
    let mut conn = db::open(&path).unwrap();
    let library = libraries::create_library(&conn, "A").unwrap();

    let tx = db::write_tx(&mut conn).unwrap();
    let before: i64 = tx.query_row("SELECT COUNT(*) FROM libraries", [], |r| r.get(0)).unwrap();
    let other = std::thread::spawn(move || {
        let other = db::open(&path).unwrap();
        other.execute("UPDATE libraries SET name = 'B' WHERE id = ?1", [library.id]).unwrap();
    });
    std::thread::sleep(std::time::Duration::from_millis(200));
    tx.execute("INSERT INTO libraries (name, created_at) VALUES ('C', 0)", []).unwrap();
    tx.commit().unwrap();
    other.join().unwrap();

    assert_eq!(before, 1);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM libraries"), 2);
    assert_eq!(count(&conn, "SELECT COUNT(*) FROM libraries WHERE name = 'B'"), 1);
}

#[test]
fn ignored_subfolders_are_left_out_and_come_back() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root = add_and_scan(&mut s.conn, library.id, &s.books);
    let big = file_id(&s.conn, &s.books.join("Sub").join("Deep").join("big.pdf"));
    marks::set_read(&mut s.conn, library.id, &[big], true).unwrap();
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM entries"), 3);

    // Ignoring Sub leaves out Sub/b.PDF and Sub/Deep/big.pdf, and keeps the read status.
    let sub = s.books.join("Sub").to_string_lossy().into_owned();
    assert_eq!(libraries::ignore_folder(&s.conn, library.id, &sub).unwrap(), vec![root]);
    let report = scan_root(&mut s.conn, root, &mut |_| {}).unwrap();
    assert_eq!((report.files, report.removed), (1, 2));
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM entries"), 1);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM read_state WHERE read = 1"), 1);
    // The folder tree no longer shows the ignored folders.
    let tree = browse::folder_tree(&s.conn, library.id).unwrap();
    assert!(tree.iter().all(|n| n.rel_path.is_empty()), "{tree:?}");
    assert_eq!(libraries::list_ignored(&s.conn, library.id).unwrap(), vec![sub.clone()]);

    // Ignoring is per library: another library with the same folder still has everything.
    let other = libraries::create_library(&s.conn, "Everything").unwrap();
    add_and_scan(&mut s.conn, other.id, &s.books);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM entries WHERE library_id = {}", other.id)), 3);

    // Stop ignoring: the documents come back, read status and all.
    assert_eq!(libraries::unignore_folder(&s.conn, library.id, &sub).unwrap(), vec![root]);
    scan_root(&mut s.conn, root, &mut |_| {}).unwrap();
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM entries WHERE library_id = {}", library.id)), 3);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM read_state WHERE library_id = {} AND read = 1", library.id)), 1);
}

#[test]
fn only_subfolders_of_the_library_can_be_ignored() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    add_and_scan(&mut s.conn, library.id, &s.books);
    let books = s.books.to_string_lossy().into_owned();
    assert!(libraries::ignore_folder(&s.conn, library.id, &books).is_err());
    assert!(libraries::ignore_folder(&s.conn, library.id, r"C:\Elsewhere").is_err());
    // A folder whose name only starts like the root's is not inside it.
    assert!(libraries::ignore_folder(&s.conn, library.id, &format!(r"{books}2\Sub")).is_err());
    assert!(libraries::list_ignored(&s.conn, library.id).unwrap().is_empty());
}

fn file_id(conn: &Connection, path: &Path) -> i64 {
    conn.query_row("SELECT id FROM files WHERE path = ?1", [path.to_string_lossy()], |r| r.get(0)).unwrap()
}

#[test]
fn deleting_a_library_forgets_files_no_library_uses() {
    let mut s = setup();
    let a = libraries::create_library(&s.conn, "A").unwrap();
    let b = libraries::create_library(&s.conn, "B").unwrap();
    add_and_scan(&mut s.conn, a.id, &s.books);
    add_and_scan(&mut s.conn, b.id, &s.books);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 3);

    // B still holds every file.
    libraries::delete_library(&s.conn, a.id).unwrap();
    assert!(libraries::forget_unused_files(&s.conn).unwrap().is_empty());
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 3);

    // Nothing holds them now.
    libraries::delete_library(&s.conn, b.id).unwrap();
    assert_eq!(libraries::forget_unused_files(&s.conn).unwrap().len(), 3);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 0);
}

#[test]
fn files_with_marks_or_annotations_are_kept() {
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root = add_and_scan(&mut s.conn, library.id, &s.books);
    let a = file_id(&s.conn, &s.books.join("a.pdf"));
    let b = file_id(&s.conn, &s.books.join("Sub").join("b.PDF"));
    marks::set_read(&mut s.conn, library.id, &[a], true).unwrap();
    s.conn
        .execute(
            "INSERT INTO annotations (file_id, copy_path, source_fingerprint, updated_at) VALUES (?1, 'x', 'y', 0)",
            [b],
        )
        .unwrap();

    // Removing the folder but keeping favorites and read status: a.pdf (read) and b.PDF
    // (annotated) stay; big.pdf is forgotten.
    libraries::remove_root(&s.conn, root).unwrap();
    assert_eq!(libraries::forget_unused_files(&s.conn).unwrap().len(), 1);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 2);

    // Adding the folder again brings back the read status.
    add_and_scan(&mut s.conn, library.id, &s.books);
    assert_eq!(count(&s.conn, &format!("SELECT read FROM read_state WHERE file_id = {a}")), 1);
    assert_eq!(count(&s.conn, "SELECT COUNT(*) FROM files"), 3);
}

#[test]
fn history_lists_opened_documents_newest_first() {
    use billy_lib::reader;
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    add_and_scan(&mut s.conn, library.id, &s.books);
    let a = file_id(&s.conn, &s.books.join("a.pdf"));
    let big = file_id(&s.conn, &s.books.join("Sub").join("Deep").join("big.pdf"));
    let names = |conn: &Connection, limit: i64| -> Vec<String> {
        browse::list_history(conn, Some(library.id), limit, None).unwrap().into_iter().map(|d| d.name).collect()
    };
    let pause = || std::thread::sleep(std::time::Duration::from_millis(5));

    assert!(names(&s.conn, 10).is_empty());
    reader::record_opened(&s.conn, a).unwrap();
    pause();
    reader::record_opened(&s.conn, big).unwrap();
    assert_eq!(names(&s.conn, 10), ["big.pdf", "a.pdf"]);
    assert_eq!(names(&s.conn, 1), ["big.pdf"]);

    // Turning pages does not count as opening.
    pause();
    reader::set_last_page(&s.conn, a, 7).unwrap();
    assert_eq!(names(&s.conn, 10), ["big.pdf", "a.pdf"]);
    pause();
    reader::record_opened(&s.conn, a).unwrap();
    assert_eq!(names(&s.conn, 10), ["a.pdf", "big.pdf"]);

    // Each library lists its own documents.
    let empty = libraries::create_library(&s.conn, "Empty").unwrap();
    assert!(browse::list_history(&s.conn, Some(empty.id), 10, None).unwrap().is_empty());

    // Missing files are left out.
    fs::remove_file(s.books.join("a.pdf")).unwrap();
    let root = libraries::list_roots(&s.conn, library.id).unwrap()[0].id;
    scan_root(&mut s.conn, root, &mut |_| {}).unwrap();
    assert_eq!(names(&s.conn, 10), ["big.pdf"]);

    // Clearing forgets the history but keeps the last page.
    reader::clear_history(&s.conn).unwrap();
    assert!(names(&s.conn, 10).is_empty());
    assert_eq!(reader::open_info(&s.conn, big).unwrap().last_page, None);
    reader::set_last_page(&s.conn, big, 3).unwrap();
    reader::clear_history(&s.conn).unwrap();
    assert_eq!(reader::open_info(&s.conn, big).unwrap().last_page, Some(3));
}

#[test]
fn history_is_on_unless_turned_off() {
    use billy_lib::db::settings;
    let s = setup();
    assert!(settings::history_enabled(&s.conn).unwrap());
    settings::set(&s.conn, "history", &serde_json::json!({ "enabled": false, "size": 20 })).unwrap();
    assert!(!settings::history_enabled(&s.conn).unwrap());
    settings::set(&s.conn, "history", &serde_json::json!({ "enabled": true })).unwrap();
    assert!(settings::history_enabled(&s.conn).unwrap());
}

#[test]
fn global_history_lists_each_file_once_from_the_preferred_library() {
    use billy_lib::reader;
    let mut s = setup();
    let first = libraries::create_library(&s.conn, "First").unwrap();
    let second = libraries::create_library(&s.conn, "Second").unwrap();
    // First holds only Sub; Second holds everything.
    add_and_scan(&mut s.conn, first.id, &s.books.join("Sub"));
    add_and_scan(&mut s.conn, second.id, &s.books);
    let a = file_id(&s.conn, &s.books.join("a.pdf"));
    let b = file_id(&s.conn, &s.books.join("Sub").join("b.PDF"));
    reader::record_opened(&s.conn, b).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    reader::record_opened(&s.conn, a).unwrap();
    let entries = |filter: Option<i64>, prefer: Option<i64>| -> Vec<(String, i64)> {
        browse::list_history(&s.conn, filter, 10, prefer).unwrap().into_iter().map(|d| (d.name, d.library_id)).collect()
    };

    // All libraries: each file once, newest first. b.PDF is in both libraries and comes from
    // the preferred one; a.pdf is only in Second.
    assert_eq!(entries(None, Some(first.id)), [("a.pdf".into(), second.id), ("b.PDF".into(), first.id)]);
    assert_eq!(entries(None, Some(second.id)), [("a.pdf".into(), second.id), ("b.PDF".into(), second.id)]);
    assert_eq!(entries(None, None), [("a.pdf".into(), second.id), ("b.PDF".into(), first.id)]);
    // One library: only its documents.
    assert_eq!(entries(Some(first.id), None), [("b.PDF".into(), first.id)]);
}

#[test]
fn new_pdf_names_are_checked() {
    use billy_lib::fs_guard::clean_pdf_name;
    assert_eq!(clean_pdf_name("  Notes  ").unwrap(), "Notes.pdf");
    assert_eq!(clean_pdf_name("Notes.PDF").unwrap(), "Notes.PDF");
    assert_eq!(clean_pdf_name("Vol. 2").unwrap(), "Vol. 2.pdf");
    assert_eq!(clean_pdf_name("Notes...").unwrap(), "Notes.pdf");
    for bad in ["", "   ", ".pdf", "a/b", "a:b", "what?", "con", "NUL.pdf", "com1.txt"] {
        assert!(clean_pdf_name(bad).is_err(), "{bad:?} should be refused");
    }
    assert!(clean_pdf_name(&"x".repeat(300)).is_err());
}

#[test]
fn renaming_never_replaces_another_file() {
    use billy_lib::fs_guard::rename_file;
    let dir = TempDir::new().unwrap();
    let a = dir.path().join("a.pdf");
    let b = dir.path().join("b.pdf");
    write_pdf(&a, "a", 100);
    write_pdf(&b, "b", 100);
    let before_b = fs::read(&b).unwrap();
    assert!(rename_file(&a, "b.pdf").is_err());
    assert_eq!(fs::read(&b).unwrap(), before_b);
    assert!(a.exists());
    // A change of case only is fine.
    let renamed = rename_file(&a, "A.pdf").unwrap();
    assert_eq!(renamed.file_name().unwrap(), "A.pdf");
    let renamed = rename_file(&renamed, "c.pdf").unwrap();
    assert!(renamed.exists() && !dir.path().join("A.pdf").exists());
    assert!(rename_file(&dir.path().join("gone.pdf"), "d.pdf").is_err());
}

#[test]
fn a_renamed_file_keeps_its_record_and_a_deleted_one_is_forgotten() {
    use billy_lib::db::missing;
    let mut s = setup();
    let library = libraries::create_library(&s.conn, "Books").unwrap();
    let root = add_and_scan(&mut s.conn, library.id, &s.books);
    let a = file_id(&s.conn, &s.books.join("a.pdf"));
    marks::set_read(&mut s.conn, library.id, &[a], true).unwrap();
    marks::set_favorite(&mut s.conn, library.id, &[a], true).unwrap();

    // Rename on disk and in Billy: the next sync finds the same record at the new path.
    let new_path = billy_lib::fs_guard::rename_file(&s.books.join("a.pdf"), "Renamed.pdf").unwrap();
    missing::rename_path(&s.conn, a, &new_path.to_string_lossy()).unwrap();
    let report = scan_root(&mut s.conn, root, &mut |_| {}).unwrap();
    assert_eq!((report.new_files, report.missing), (0, 0));
    assert_eq!(file_id(&s.conn, &new_path), a);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM read_state WHERE file_id = {a} AND read = 1")), 1);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM favorites WHERE file_id = {a}")), 1);

    // A name another record still has is refused.
    let b = file_id(&s.conn, &s.books.join("Sub").join("b.PDF"));
    assert!(missing::rename_path(&s.conn, a, &s.books.join("Sub").join("b.PDF").to_string_lossy()).is_err());

    // Deleting forgets the file in every library.
    let other = libraries::create_library(&s.conn, "Other").unwrap();
    add_and_scan(&mut s.conn, other.id, &s.books);
    let (_, fingerprint) = missing::forget_file(&mut s.conn, a).unwrap();
    assert!(fingerprint.is_some());
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM files WHERE id = {a}")), 0);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM entries WHERE file_id = {a}")), 0);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM favorites WHERE file_id = {a}")), 0);
    assert_eq!(count(&s.conn, &format!("SELECT COUNT(*) FROM entries WHERE file_id = {b}")), 2);
}
