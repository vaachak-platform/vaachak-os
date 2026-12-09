//! Host tests for the library title and duplicate-book rules.

extern crate alloc;

mod titles {
    include!("../src/vaachak_x4/library/titles.rs");
}
mod dedupe {
    include!("../src/vaachak_x4/library/dedupe.rs");
}
mod order {
    include!("../src/vaachak_x4/library/order.rs");
}

use dedupe::{BookKey, find_duplicate, normalize_identifier, same_file_name_and_size, title_key};
use titles::friendly_title;

#[test]
fn friendly_titles_hide_83_names() {
    assert_eq!(friendly_title("/BOOKS/POIROTIN.TXT"), "Poirotin");
    assert_eq!(friendly_title("GARUDPUR.EPU"), "Garudpur");
    assert_eq!(friendly_title("THE_SIGN.EPUB"), "The Sign");
    assert_eq!(friendly_title("Dracula"), "Dracula");
    assert_eq!(
        friendly_title("The Hound of the Baskervilles"),
        "The Hound of the Baskervilles"
    );
    assert_eq!(friendly_title("notes.md"), "notes");
}

#[test]
fn identifiers_ignore_prefix_case_and_hyphens() {
    assert_eq!(
        normalize_identifier("urn:ISBN:978-0-14-143951-8"),
        normalize_identifier("9780141439518")
    );
    assert_eq!(normalize_identifier("  "), None);
}

#[test]
fn titles_ignore_article_punctuation_and_author_order() {
    assert_eq!(
        title_key("The Hound of the Baskervilles", "Arthur Conan Doyle"),
        title_key(
            "Hound of the Baskervilles: Another Adventure",
            "Doyle, Arthur Conan"
        )
    );
    assert_ne!(
        title_key("Dracula", "Bram Stoker"),
        title_key("Dracula's Guest", "Bram Stoker")
    );
    // Devanagari titles keep their letters.
    assert_eq!(
        title_key("रामायण", "वाल्मीकि"),
        title_key(" रामायण ", "वाल्मीकि")
    );
}

#[test]
fn same_book_from_two_catalogs_is_found() {
    let library = vec![
        BookKey::new(None, "Middlemarch", "George Eliot"),
        BookKey::new(Some("urn:uuid:1234-ABCD"), "Kim", "Rudyard Kipling"),
    ];
    let gutenberg = BookKey::new(
        Some("http://www.gutenberg.org/ebooks/145"),
        "Middlemarch",
        "Eliot, George",
    );
    assert_eq!(find_duplicate(&gutenberg, &library), Some(0));
    let by_id = BookKey::new(Some("1234abcd"), "Kim (illustrated)", "Kipling");
    assert_eq!(find_duplicate(&by_id, &library), Some(1));
    let new_book = BookKey::new(None, "Persuasion", "Jane Austen");
    assert_eq!(find_duplicate(&new_book, &library), None);
}

#[test]
fn transfer_copies_match_name_and_size() {
    assert!(same_file_name_and_size(
        "POIROTIN.TXT",
        1200,
        "poirotin.txt",
        1200
    ));
    assert!(!same_file_name_and_size(
        "POIROTIN.TXT",
        1200,
        "POIROTIN.TXT",
        1300
    ));
}

#[test]
fn book_type_is_the_same_label_everywhere() {
    use titles::book_type_label;
    assert_eq!(book_type_label("RAMAYAN.EPU"), "EPUB");
    assert_eq!(book_type_label("/BOOKS/Alice.epub"), "EPUB");
    assert_eq!(book_type_label("POIROTIN.TXT"), "TXT");
    assert_eq!(book_type_label("notes.md"), "TXT");
    assert_eq!(book_type_label("SLEEP.BMP"), "File");
    assert_eq!(book_type_label("README"), "File");
}

#[test]
fn chosen_title_prefers_book_then_saved_then_file_name() {
    use titles::choose_title;
    assert_eq!(
        choose_title(
            "ALICES-A.EPU",
            Some("Alice's Adventures in Wonderland"),
            "ALICES-A.EPU"
        ),
        "Alice's Adventures in Wonderland"
    );
    assert_eq!(choose_title("DRACULA.EPU", None, "Dracula"), "Dracula");
    assert_eq!(choose_title("DRACULA.EPU", None, "DRACULA.EPU"), "Dracula");
    assert_eq!(choose_title("/BOOKS/POIROTIN.TXT", None, ""), "Poirotin");
    assert_eq!(choose_title("THEHOUND.EPU", Some("  "), ""), "Thehound");
}

#[test]
fn recent_list_puts_the_last_opened_book_first_once() {
    let book = |line: &str, id: &str| line.split('|').next() == Some(id);
    let list = order::push_recent("", "A|a.epub", &|l| book(l, "A"), 3);
    assert_eq!(list, "A|a.epub\n");
    let list = order::push_recent(&list, "B|b.epub", &|l| book(l, "B"), 3);
    assert_eq!(list, "B|b.epub\nA|a.epub\n");
    // Reopening A moves it to the top with its new position.
    let list = order::push_recent(&list, "A|a.epub|ch2", &|l| book(l, "A"), 3);
    assert_eq!(list, "A|a.epub|ch2\nB|b.epub\n");
    let list = order::push_recent(&list, "C|c", &|l| book(l, "C"), 3);
    let list = order::push_recent(&list, "D|d", &|l| book(l, "D"), 3);
    assert_eq!(list, "D|d\nC|c\nA|a.epub|ch2\n");
}

#[test]
fn later_file_times_sort_higher() {
    let key = order::fat_time_key;
    assert!(key(56, 11, 8, 17, 30, 0) > key(56, 11, 8, 17, 29, 58));
    assert!(key(56, 0, 0, 0, 0, 0) > key(55, 11, 30, 23, 59, 58));
    assert!(key(56, 3, 0, 0, 0, 0) > key(56, 2, 30, 23, 0, 0));
    assert_eq!(key(0, 0, 0, 0, 0, 0), 0);
}

#[test]
fn added_list_seeds_from_the_catalog_ledger_and_ranks_above_dates() {
    let tsv =
        "urn:1\tDracula\tStoker\tDRACULA.EPU\nbad line\nurn:2\tThe Gold Bag\tWells\tTHEGOL~1.EPU\n";
    assert_eq!(order::ledger_files(tsv), "DRACULA.EPU\nTHEGOL~1.EPU\n");
    assert!(order::added_rank(1) > order::added_rank(0));
    let newest_date = order::dated_rank(order::fat_time_key(127, 11, 30, 23, 59, 58));
    assert!(order::added_rank(0) > newest_date);
}

#[test]
fn added_list_is_cut_back_to_whole_recent_lines() {
    let mut list = String::new();
    let mut i = 0;
    while list.len() <= order::ADDED_KEEP_BYTES * 2 {
        list.push_str(&format!("BOOK{:04}.EPU\n", i));
        i += 1;
    }
    let kept = order::trimmed_added(&list).unwrap();
    assert!(kept.len() <= order::ADDED_KEEP_BYTES);
    assert!(kept.ends_with(&format!("BOOK{:04}.EPU\n", i - 1)));
    assert!(kept.starts_with("BOOK"));
    assert_eq!(order::trimmed_added("A.EPU\n"), None);
}
