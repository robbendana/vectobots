//! Tests for the Notion import. A child of `notion_import`.

use super::*;
use crate::db::Db;
use crate::runner::Config;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

struct W {
    app: Arc<App>,
    dir: PathBuf,
}

impl Drop for W {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn world() -> W {
    let dir = std::env::temp_dir().join(format!("notion-test-{}-{}", std::process::id(), crate::short_id()));
    std::fs::create_dir_all(dir.join("data")).unwrap();
    let db = Db::open(&dir.join("data").join("app.sqlite")).unwrap();
    db.with(crate::features::migrate);
    let app = App::new(
        db,
        Config { data_dir: dir.join("data"), workspace: dir.clone(), user_name: "Tester".into(), bin_dir: dir.clone(), api_url: "http://127.0.0.1:1".into(), bot_token: "t".repeat(24), run_timeout: Duration::from_secs(5), default_harness: "claude".into() },
        None,
    );
    W { app, dir }
}

const ID: &str = "0123456789abcdef0123456789abcdef";
const ID2: &str = "fedcba9876543210fedcba9876543210";

fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    notes::zip_stored(&files.iter().map(|(n, t)| (n.to_string(), t.as_bytes().to_vec())).collect::<Vec<_>>())
}

fn read(w: &W, rel: &str) -> Option<String> {
    std::fs::read_to_string(notes::vault_dir(&w.app).join(rel)).ok()
}

#[test]
fn notion_names_lose_their_ids_and_keep_their_words() {
    assert_eq!(clean_name(&format!("Launch plan {ID}.md")), "Launch plan");
    assert_eq!(clean_name(&format!("Reuni\u{f3}n con Ana {ID2}")), "Reuni\u{f3}n con Ana");
    assert_eq!(clean_name(ID), "Untitled");
    assert_eq!(clean_name("Plain name.md"), "Plain name");
    assert_eq!(clean_name("a/b: c? [x]"), "a b c x");
    assert_eq!(clean_name("..."), "Untitled");
    // A word that merely ends in hex letters is not an id.
    assert_eq!(clean_name("Facade deadbeef"), "Facade deadbeef");
}

#[test]
fn inflate_reads_fixed_and_dynamic_blocks() {
    let fixed = [203u8, 72, 205, 201, 201, 87, 200, 64, 39, 1];
    assert_eq!(String::from_utf8(inflate(&fixed, 1000).unwrap()).unwrap(), "hello hello hello hello");
    let dynamic: Vec<u8> = vec![
        237, 205, 193, 9, 195, 48, 16, 5, 209, 86, 126, 1, 33, 101, 228, 104, 210, 130, 172, 221, 88, 11, 70, 50, 182, 68, 72, 247, 113, 74, 240, 49, 48, 215, 97, 224, 77, 173, 251, 161, 52, 183, 209, 213, 139, 107, 77,
        163, 230, 114, 215, 116, 177, 63, 247, 200, 81, 23, 197, 33, 243, 28, 230, 166, 86, 245, 216, 195, 210, 231, 166, 119, 244, 162, 164, 87, 27, 213, 126, 215, 118, 222, 126, 29, 1, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7, 7,
        7, 7, 7, 7, 255, 83, 252, 11,
    ];
    let t = ("Notes about the launch. ".repeat(3) + "Pricing is decided on Friday, with a founding price. ").repeat(40);
    assert_eq!(String::from_utf8(inflate(&dynamic, 100_000).unwrap()).unwrap(), t);
    assert!(inflate(&dynamic, 100).is_err(), "the size limit holds");
    assert!(inflate(&[1, 2, 3], 100).is_err());
}

#[test]
fn a_deflated_page_in_a_real_zip_is_read() {
    let comp: Vec<u8> = vec![203, 72, 205, 201, 201, 87, 200, 64, 39, 1];
    let name = b"Page.md";
    let mut z = Vec::new();
    z.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    z.extend_from_slice(&[20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    z.extend_from_slice(&(comp.len() as u32).to_le_bytes());
    z.extend_from_slice(&23u32.to_le_bytes());
    z.extend_from_slice(&(name.len() as u16).to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(name);
    z.extend_from_slice(&comp);
    let cd = z.len();
    z.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    z.extend_from_slice(&[20, 0, 20, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    z.extend_from_slice(&(comp.len() as u32).to_le_bytes());
    z.extend_from_slice(&23u32.to_le_bytes());
    z.extend_from_slice(&(name.len() as u16).to_le_bytes());
    z.extend_from_slice(&[0u8; 12]);
    z.extend_from_slice(&0u32.to_le_bytes());
    z.extend_from_slice(name);
    let cd_len = z.len() - cd;
    z.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    z.extend_from_slice(&[0u8; 4]);
    z.extend_from_slice(&1u16.to_le_bytes());
    z.extend_from_slice(&1u16.to_le_bytes());
    z.extend_from_slice(&(cd_len as u32).to_le_bytes());
    z.extend_from_slice(&(cd as u32).to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    let mut budget = 1_000_000;
    let files = read_zip(&z, &mut budget).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].0, "Page.md");
    assert_eq!(String::from_utf8_lossy(&files[0].1), "hello hello hello hello");
    assert!(read_zip(b"not a zip at all, just words and more words here", &mut budget).is_err());
}

/// A zip whose central directory lists the same stored file many times (all pointing at one local header).
fn zip_with_repeats(payload: &[u8], times: usize, declared_size: u32) -> Vec<u8> {
    let name = b"a.md";
    let mut z = Vec::new();
    z.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    z.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    z.extend_from_slice(&(name.len() as u16).to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z.extend_from_slice(name);
    z.extend_from_slice(payload);
    let cd = z.len();
    for _ in 0..times {
        z.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
        z.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        z.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        z.extend_from_slice(&declared_size.to_le_bytes());
        z.extend_from_slice(&(name.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0u8; 12]);
        z.extend_from_slice(&0u32.to_le_bytes());
        z.extend_from_slice(name);
    }
    let cd_len = z.len() - cd;
    z.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    z.extend_from_slice(&[0u8; 4]);
    z.extend_from_slice(&(times as u16).to_le_bytes());
    z.extend_from_slice(&(times as u16).to_le_bytes());
    z.extend_from_slice(&(cd_len as u32).to_le_bytes());
    z.extend_from_slice(&(cd as u32).to_le_bytes());
    z.extend_from_slice(&0u16.to_le_bytes());
    z
}

#[test]
fn many_entries_pointing_at_the_same_stored_bytes_cannot_fill_memory() {
    let payload = vec![b'x'; 10_000];
    // 200 entries x 10,000 bytes = 2 MB of copies from a 10 KB payload; the budget allows only 50,000.
    let z = zip_with_repeats(&payload, 200, 10_000);
    let mut budget = 50_000;
    assert!(read_zip(&z, &mut budget).is_err());
    // The same zip with a budget that fits is read, and the budget is used up as it goes.
    let mut big = 10_000_000;
    assert_eq!(read_zip(&z, &mut big).unwrap().len(), 200);
    assert_eq!(big, 10_000_000 - 200 * 10_000);
    // A stored entry whose declared size is smaller than the bytes it copies is refused.
    let lie = zip_with_repeats(&payload, 3, 0);
    let mut b2 = 1_000_000;
    assert!(read_zip(&lie, &mut b2).is_err());
}

fn export() -> Vec<u8> {
    zip(&[
        (&format!("Projects {ID}.md"), "# Projects\n\nAll my projects live here.\n"),
        (
            &format!("Projects {ID}/Launch plan {ID2}.md"),
            &format!("# Launch plan\n\nThe founding price is ninety nine dollars. See [Pricing](Launch%20plan%20{ID2}/Pricing%20{ID}.md) and [the site](https://example.com/x).\n\n![shot](Launch%20plan/shot.png)\n"),
        ),
        (&format!("Projects {ID}/Launch plan {ID2}/Pricing {ID}.md"), "# Pricing\n\nNinety nine dollars for the first fifty buyers, decided on Friday.\n"),
        (&format!("Projects {ID}/Launch plan {ID2}/shot.png"), "PNGDATA"),
        (&format!("Projects {ID}/table {ID}.csv"), "a,b"),
        (&format!("Journal {ID2}.md"), "# Journal\n\nThe bank password is hunter22 and the card number is 4111 1111 1111 1111.\n"),
    ])
}

#[test]
fn a_first_look_writes_nothing_and_the_import_keeps_titles_and_folders() {
    let w = world();
    let z = export();
    let look = run_import(&w.app, "export.zip", &z, true, true).unwrap();
    assert_eq!(look["pages"], 3);
    assert_eq!(look["images"], 1);
    assert_eq!(look["otherFiles"], 1);
    assert_eq!(look["heldBack"], 1, "the page with a password stays out");
    assert!(read(&w, "Areas/Notion/Projects.md").is_none(), "a first look writes nothing");

    let done = run_import(&w.app, "export.zip", &z, false, true).unwrap();
    assert_eq!(done["pages"], 3);
    let top = read(&w, "Areas/Notion/Projects.md").unwrap();
    assert!(top.contains("# Projects") && top.contains("source: notion") && top.contains("All my projects"));
    let plan = read(&w, "Areas/Notion/Projects/Launch plan.md").unwrap();
    assert!(plan.contains("founding price"));
    assert!(plan.contains("[[Areas/Notion/Projects/Launch plan/Pricing]]"), "{plan}");
    assert!(plan.contains("[the site](https://example.com/x)"), "outside links stay");
    assert!(plan.contains("Images are not imported") && !plan.contains("shot.png"));
    assert!(read(&w, "Areas/Notion/Projects/Launch plan/Pricing.md").is_some());
    assert!(read(&w, "Areas/Notion/Journal.md").is_none(), "held back");
    let cards: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM mem_cards WHERE origin = 'vault' AND text LIKE '%founding price%'", [], |r| r.get(0)).unwrap());
    assert!(cards >= 1, "imported notes are recalled like any note");
    let hist: i64 = w.app.db.with(|c| c.query_row("SELECT COUNT(*) FROM notion_imports", [], |r| r.get(0)).unwrap());
    assert_eq!(hist, 1);
}

#[test]
fn an_import_never_overwrites_and_the_same_import_twice_adds_nothing() {
    let w = world();
    let dir = notes::vault_dir(&w.app).join("Areas/Notion");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("Projects.md"), "MY OWN NOTE, not from Notion").unwrap();
    let z = export();
    let first = run_import(&w.app, "export.zip", &z, false, true).unwrap();
    assert_eq!(read(&w, "Areas/Notion/Projects.md").unwrap(), "MY OWN NOTE, not from Notion", "an existing note is never touched");
    assert!(read(&w, "Areas/Notion/Projects (2).md").unwrap().contains("All my projects"));
    assert_eq!(first["renamed"], 1);
    let again = run_import(&w.app, "export.zip", &z, false, true).unwrap();
    assert_eq!(again["pages"], 0, "{again}");
    assert_eq!(again["alreadyThere"], 3);
    assert!(read(&w, "Areas/Notion/Projects (3).md").is_none());
}

#[test]
fn a_nested_zip_one_md_file_and_stale_marking_work() {
    let w = world();
    let inner = zip(&[(&format!("Export-x/Ideas {ID}/Big idea {ID2}.md"), "# Big idea\n\nA long enough line about a big idea for the coaching business.\n")]);
    let outer = notes::zip_stored(&[("Export-abc-Part-1.zip".to_string(), inner)]);
    let r = run_import(&w.app, "outer.zip", &outer, false, false).unwrap();
    assert_eq!(r["pages"], 1);
    let n = read(&w, "Areas/Notion/Ideas/Big idea.md").unwrap();
    assert!(n.contains("status: stale"), "the owner can keep imports out of recall");
    let single = run_import(&w.app, "Loose page abc.md", b"# Loose\n\nJust one page with some words in it, long enough.", false, true).unwrap();
    assert_eq!(single["pages"], 1);
    assert!(read(&w, "Areas/Notion/Loose page abc.md").is_some());
    assert!(run_import(&w.app, "empty.zip", &zip(&[("a.png", "x")]), false, true).is_err());
}

#[test]
fn a_very_long_page_is_split_into_linked_parts() {
    let w = world();
    let para = "A paragraph of plain words that fills the page up nicely. ".repeat(40);
    let body = format!("# Long\n\n{}", vec![para; 60].join("\n\n"));
    assert!(body.len() > notes::MAX_NOTE);
    let r = run_import(&w.app, "Long.md", body.as_bytes(), false, true).unwrap();
    assert_eq!(r["pages"], 1);
    let first = read(&w, "Areas/Notion/Long.md").unwrap();
    assert!(first.len() <= notes::MAX_NOTE && first.contains("Continues in [[Areas/Notion/Long (part 2)]]"));
    assert!(read(&w, "Areas/Notion/Long (part 2).md").unwrap().contains("Continued from [[Areas/Notion/Long]]"));
}

#[test]
fn the_same_long_page_imported_twice_adds_no_copies() {
    let w = world();
    let para = "A paragraph of plain words that fills the page up nicely. ".repeat(40);
    let body = format!("# Long\n\n{}", vec![para; 60].join("\n\n"));
    let first = run_import(&w.app, "Long.md", body.as_bytes(), false, true).unwrap();
    assert_eq!(first["pages"], 1);
    let again = run_import(&w.app, "Long.md", body.as_bytes(), false, true).unwrap();
    assert_eq!(again["pages"], 0, "{again}");
    assert!(read(&w, "Areas/Notion/Long (2).md").is_none());
    assert!(read(&w, "Areas/Notion/Long (2) (part 2).md").is_none());
}

#[test]
fn a_name_that_climbs_out_of_the_export_writes_nothing_outside_the_notes() {
    let w = world();
    let z = zip(&[
        ("../escape.md", "# Escape\n\nThis page tries to climb out of the notes folder with a dotted name."),
        ("Export/../../escape2.md", "# Escape two\n\nThis page also tries to climb out with a longer dotted path."),
        (&format!("Export/Fine {ID}.md"), "# Fine\n\nThis is an ordinary page with enough words to be kept."),
    ]);
    let _ = run_import(&w.app, "bad.zip", &z, false, true);
    let vault = notes::vault_dir(&w.app);
    for bad in ["escape.md", "escape2.md"] {
        assert!(!vault.parent().unwrap().join(bad).exists() && !vault.join(bad).exists(), "{bad} escaped");
        assert!(!w.dir.join(bad).exists() && !w.dir.join("data").join(bad).exists());
    }
    for (rel, _) in notes::walk(&vault) {
        assert!(!rel.contains(".."), "{rel}");
    }
}

#[test]
fn notes_imported_with_the_switch_off_are_closed_to_bots_and_missing_from_home() {
    let w = world();
    let bot = w.app.db.create_bot("Ann", "#fff", "visor", "none", None, true);
    let page = "# Idea\n\nA long enough line about an idea for the coaching business.\n";
    run_import(&w.app, "Idea abc.md", page.as_bytes(), false, false).unwrap();
    run_import(&w.app, "Shared abc.md", page.replace("Idea", "Shared").as_bytes(), false, true).unwrap();
    assert!(read(&w, "Areas/Notion/Idea abc.md").unwrap().contains("bots: off"));
    let ask = |p: &str| notes::bot_read_for_test(&w.app, &bot, p);
    let err = ask("Areas/Notion/Idea abc.md").unwrap_err();
    assert_eq!(err.0, axum::http::StatusCode::FORBIDDEN);
    assert!(ask("Areas/Notion/Shared abc.md").unwrap().contains("Shared"), "notes shared with the Bots read fine");
    let wr = notes::append(&w.app, &bot, "Areas/Notion/Idea abc.md", "more", false);
    assert_eq!(wr.unwrap_err().0, axum::http::StatusCode::FORBIDDEN);
    notes::rebuild_home(&w.app);
    let home = read(&w, "Home.md").unwrap();
    assert!(!home.contains("Idea abc") && home.contains("Shared abc"), "{home}");
    assert!(read(&w, "Areas/Notion/Idea abc.md").unwrap().contains("coaching business"));
}
