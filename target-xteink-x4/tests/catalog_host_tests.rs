//! Host tests for the Get books catalog client: URLs, HTTP framing, the
//! OPDS 1 and OPDS 2 readers, catalog lists and download names.

#![allow(dead_code)]

extern crate alloc;

mod library {
    pub mod dedupe {
        include!("../src/vaachak_x4/library/dedupe.rs");
    }
}
mod catalog {
    pub mod url {
        include!("../src/vaachak_x4/catalog/url.rs");
    }
    pub mod http {
        include!("../src/vaachak_x4/catalog/http.rs");
    }
    pub mod opds {
        include!("../src/vaachak_x4/catalog/opds.rs");
    }
    pub mod sources {
        include!("../src/vaachak_x4/catalog/sources.rs");
    }
    pub mod shelf {
        include!("../src/vaachak_x4/catalog/shelf.rs");
    }
}

use catalog::http::{
    ChunkedDecoder, build_get_request, find_head_end, meta_refresh_url, parse_head,
};
use catalog::opds::{BookFormat, FeedReader, JsonFeedReader, XmlFeedReader};
use catalog::url::{Scheme, fill_search_template, parse, resolve};

fn read_xml_in_pieces(xml: &str, piece: usize) -> catalog::opds::Feed {
    let mut reader = XmlFeedReader::new();
    for chunk in xml.as_bytes().chunks(piece) {
        reader.feed_bytes(chunk);
    }
    reader.finish()
}

fn read_json_in_pieces(json: &str, piece: usize) -> catalog::opds::Feed {
    let mut reader = JsonFeedReader::new();
    for chunk in json.as_bytes().chunks(piece) {
        reader.feed_bytes(chunk);
    }
    reader.finish()
}

#[test]
fn urls_split_and_resolve() {
    let u = parse("https://www.gutenberg.org/ebooks/search.opds/?query=austen#x").unwrap();
    assert_eq!(u.scheme, Scheme::Https);
    assert_eq!(u.host, "www.gutenberg.org");
    assert_eq!(u.port, 443);
    assert_eq!(u.path, "/ebooks/search.opds/?query=austen");
    let u = parse("http://192.168.1.20:8080").unwrap();
    assert_eq!((u.host, u.port, u.path), ("192.168.1.20", 8080, "/"));
    assert!(parse("ftp://x.org/").is_none());
    assert!(parse("https://user:pw@x.org/").is_none());

    let base = "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads";
    assert_eq!(
        resolve(base, "/ebooks/1342.opds").unwrap(),
        "https://www.gutenberg.org/ebooks/1342.opds"
    );
    assert_eq!(
        resolve(base, "?sort_order=downloads&start_index=26").unwrap(),
        "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads&start_index=26"
    );
    assert_eq!(
        resolve("http://h:8080/opds/root.xml", "../books/a.epub").unwrap(),
        "http://h:8080/books/a.epub"
    );
    assert_eq!(
        resolve("http://h:8080/opds/root.xml", "new.xml").unwrap(),
        "http://h:8080/opds/new.xml"
    );
    assert_eq!(
        resolve(base, "//cdn.example.org/x.epub").unwrap(),
        "https://cdn.example.org/x.epub"
    );
    assert_eq!(
        resolve(base, "https://other.org/a").unwrap(),
        "https://other.org/a"
    );
}

#[test]
fn search_templates_fill_in() {
    assert_eq!(
        fill_search_template(
            "https://www.gutenberg.org/ebooks/search.opds/?query={searchTerms}",
            "jane austen"
        ),
        "https://www.gutenberg.org/ebooks/search.opds/?query=jane+austen"
    );
    assert_eq!(
        fill_search_template("https://x.org/search?q={searchTerms}&p={startPage?}", "a&b"),
        "https://x.org/search?q=a%26b&p="
    );
    assert_eq!(
        fill_search_template("https://openlibrary.org/opds/search{?query}", "dune"),
        "https://openlibrary.org/opds/search?query=dune"
    );
}

#[test]
fn http_request_and_head() {
    let u = parse("http://h.local:8080/opds?x=1").unwrap();
    let req = build_get_request(&u, "application/atom+xml", None);
    assert!(req.starts_with("GET /opds?x=1 HTTP/1.1\r\nHost: h.local:8080\r\n"));
    assert!(req.contains("Connection: close\r\n"));
    assert!(req.ends_with("\r\n\r\n"));

    let raw = b"HTTP/1.1 302 Found\r\nLocation: /cache/epub/1342/pg1342.epub\r\nContent-Length: 0\r\n\r\nrest";
    let end = find_head_end(raw).unwrap();
    assert_eq!(&raw[end..], b"rest");
    let head = parse_head(&raw[..end]).unwrap();
    assert_eq!(head.status, 302);
    assert!(head.is_redirect());
    assert_eq!(
        head.location.as_deref(),
        Some("/cache/epub/1342/pg1342.epub")
    );
    assert_eq!(head.content_length, Some(0));

    let head = parse_head(
        b"HTTP/1.1 200 OK\r\nContent-Type: application/opds+json; charset=utf-8\r\nTransfer-Encoding: chunked\r\n\r\n",
    )
    .unwrap();
    assert!(head.chunked && head.is_json());
}

#[test]
fn chunked_bodies_decode_in_any_pieces() {
    let body =
        b"4\r\nWiki\r\n6;ext=1\r\npedia \r\nE\r\nin \r\n\r\nchunks.\r\n0\r\nX-Trailer: y\r\n\r\n";
    for piece in [1usize, 2, 3, 7, 64] {
        let mut dec = ChunkedDecoder::new();
        let mut out = Vec::new();
        for chunk in body.chunks(piece) {
            assert!(dec.feed(chunk, &mut |b| out.extend_from_slice(b)));
        }
        assert!(dec.is_done());
        assert_eq!(out, b"Wikipedia in \r\n\r\nchunks.");
    }
    let mut dec = ChunkedDecoder::new();
    assert!(!dec.feed(b"zz\r\n", &mut |_| {}));
}

const GUTENBERG_LIST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opds="http://opds-spec.org/" xmlns:dc="http://purl.org/dc/terms/">
<id>https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads</id>
<title>Project Gutenberg: Most popular</title>
<link rel="search" type="application/opensearchdescription+xml" title="Project Gutenberg Catalog Search" href="https://www.gutenberg.org/catalog/osd-books.xml"/>
<link rel="next" title="Next Page" type="application/atom+xml;profile=opds-catalog" href="/ebooks/search.opds/?sort_order=downloads&amp;start_index=26"/>
<!-- a comment with <entry> inside -->
<entry>
<updated>2026-12-09T00:00:00+00:00</updated>
<title>Pride and Prejudice</title>
<content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml">Jane Austen<title>not this</title></div></content>
<id>urn:gutenberg:1342:2</id>
<author><name>Austen, Jane</name></author>
<link type="image/jpeg" rel="http://opds-spec.org/image/thumbnail" href="/cache/epub/1342/pg1342.cover.small.jpg"/>
<link type="application/atom+xml;profile=opds-catalog" rel="subsection" href="/ebooks/1342.opds"/>
</entry>
<entry>
<title>Frankenstein; Or, The Modern Prometheus</title>
<id>urn:gutenberg:84:2</id>
<link type="application/atom+xml;profile=opds-catalog" rel="subsection" href="/ebooks/84.opds"/>
</entry>
</feed>"#;

#[test]
fn gutenberg_list_reads_as_sections() {
    for piece in [1usize, 5, 13, 4096] {
        let feed = read_xml_in_pieces(GUTENBERG_LIST, piece);
        assert_eq!(feed.title, "Project Gutenberg: Most popular");
        assert_eq!(
            feed.next_href.as_deref(),
            Some("/ebooks/search.opds/?sort_order=downloads&start_index=26")
        );
        assert_eq!(
            feed.search_description.as_deref(),
            Some("https://www.gutenberg.org/catalog/osd-books.xml")
        );
        assert_eq!(feed.entries.len(), 2);
        let e = &feed.entries[0];
        assert_eq!(e.title, "Pride and Prejudice");
        assert_eq!(e.author, "Austen, Jane");
        assert_eq!(e.id, "urn:gutenberg:1342:2");
        assert!(e.is_section());
        assert_eq!(e.nav_href, "/ebooks/1342.opds");
        assert_eq!(feed.entries[1].author, "");
    }
}

const GUTENBERG_BOOK: &str = r#"<feed xmlns="http://www.w3.org/2005/Atom">
<title>Pride and Prejudice by Jane Austen</title>
<entry>
<title>Pride and Prejudice</title>
<author><name>Austen, Jane</name></author>
<id>urn:gutenberg:1342:2</id>
<link type="application/epub+zip" rel="http://opds-spec.org/acquisition" title="EPUB3 (E-readers incl. Send-to-Kindle)" length="25000000" href="/ebooks/1342.epub3.images"/>
<link type="application/epub+zip" rel="http://opds-spec.org/acquisition" title="EPUB (no images, older E-readers)" length="490000" href="/ebooks/1342.epub.noimages"/>
<link type="application/x-mobipocket-ebook" rel="http://opds-spec.org/acquisition" href="/ebooks/1342.kf8.images"/>
<link type="text/plain; charset=utf-8" rel="http://opds-spec.org/acquisition" href="/ebooks/1342.txt.utf-8"/>
</entry>
<entry>
<title>By Austen, Jane</title>
<link type="application/atom+xml;profile=opds-catalog" rel="related" href="/ebooks/author/68.opds"/>
</entry>
</feed>"#;

#[test]
fn gutenberg_book_picks_no_images_epub() {
    let feed = read_xml_in_pieces(GUTENBERG_BOOK, 9);
    let book = &feed.entries[0];
    assert!(book.is_book());
    assert_eq!(book.book_format, Some(BookFormat::Epub));
    assert_eq!(book.book_href, "/ebooks/1342.epub.noimages");
    assert_eq!(book.book_size, Some(490000));
    assert!(feed.entries[1].is_section());
}

const STANDARD_EBOOKS: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:media="http://search.yahoo.com/mrss/">
	<title>Standard Ebooks - New Releases</title>
	<link href="https://standardebooks.org/opensearch" rel="search" title="Standard Ebooks" type="application/opensearchdescription+xml"/>
	<entry>
		<id>https://standardebooks.org/ebooks/a-a-milne/when-we-were-very-young</id>
		<title>When We Were Very Young</title>
		<author>
			<name>A. A. Milne</name>
			<uri>https://standardebooks.org/ebooks/a-a-milne</uri>
		</author>
		<link href="https://standardebooks.org/ebooks/a-a-milne/when-we-were-very-young" rel="alternate" title="This ebook’s page at Standard Ebooks" type="application/xhtml+xml"/>
		<link href="https://standardebooks.org/ebooks/a-a-milne/when-we-were-very-young/downloads/a-a-milne_when-we-were-very-young.epub?source=feed" length="322111" rel="enclosure" title="Recommended compatible epub" type="application/epub+zip"/>
		<link href="https://standardebooks.org/ebooks/a-a-milne/when-we-were-very-young/downloads/a-a-milne_when-we-were-very-young_advanced.epub?source=feed" length="510132" rel="enclosure" title="Advanced epub" type="application/epub+zip"/>
		<link href="https://standardebooks.org/ebooks/a-a-milne/when-we-were-very-young/downloads/a-a-milne_when-we-were-very-young.kepub.epub?source=feed" length="251669" rel="enclosure" title="Kobo Kepub epub" type="application/kepub+zip"/>
	</entry>
</feed>"#;

#[test]
fn standard_ebooks_new_releases_offer_compatible_epub() {
    let feed = read_xml_in_pieces(STANDARD_EBOOKS, 17);
    assert_eq!(feed.entries.len(), 1);
    let e = &feed.entries[0];
    assert_eq!(e.title, "When We Were Very Young");
    assert_eq!(e.author, "A. A. Milne");
    assert!(
        e.book_href
            .ends_with("a-a-milne_when-we-were-very-young.epub?source=feed")
    );
    assert_eq!(e.book_size, Some(322111));
}

#[test]
fn opensearch_description_gives_template() {
    let osd = r#"<?xml version="1.0"?><OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
<Url type="text/html" template="https://www.gutenberg.org/ebooks/search/?query={searchTerms}"/>
<Url type="application/atom+xml;profile=opds-catalog" template="https://www.gutenberg.org/ebooks/search.opds/?query={searchTerms}"/>
</OpenSearchDescription>"#;
    let feed = read_xml_in_pieces(osd, 11);
    assert_eq!(
        feed.search_template.as_deref(),
        Some("https://www.gutenberg.org/ebooks/search.opds/?query={searchTerms}")
    );
}

#[test]
fn paid_links_and_entities() {
    let xml = r#"<feed><entry><title>Tom &amp; Jerry &#8212; &#x41;</title>
<link rel="http://opds-spec.org/acquisition/buy" type="application/epub+zip" href="/buy"/>
</entry><entry><title>Free</title>
<link rel='http://opds-spec.org/acquisition/open-access' type='application/epub+zip' href='/a?x=1&amp;y=2'/>
</entry></feed>"#;
    let feed = read_xml_in_pieces(xml, 3);
    // The paid-only entry has nothing we can open, so it is left out.
    assert_eq!(feed.entries.len(), 1);
    assert_eq!(feed.entries[0].title, "Free");
    assert_eq!(feed.entries[0].book_href, "/a?x=1&y=2");
    assert_eq!(
        catalog::opds::decode_entities(b"Tom &amp; Jerry &#8212; &#x41; &bogus; a&b"),
        "Tom & Jerry \u{2014} A &bogus; a&b"
    );
}

const OPDS2: &str = r#"{
  "@context": "https://readium.org/webpub-manifest/context.jsonld",
  "metadata": {"title": "Example \"Library\"", "numberOfItems": 2},
  "links": [
    {"rel": "self", "href": "/opds2/home.json", "type": "application/opds+json"},
    {"rel": ["next"], "href": "/opds2/home.json?page=2", "type": "application/opds+json"},
    {"rel": "search", "href": "/opds2/search{?query}", "type": "application/opds+json", "templated": true}
  ],
  "navigation": [
    {"href": "/opds2/new.json", "title": "New Publications", "type": "application/opds+json", "rel": "current"},
    {"href": "/opds2/popular.json", "title": "Most Popular", "type": "application/opds+json", "properties": {"numberOfItems": 5}}
  ],
  "publications": [
    {
      "metadata": {
        "@type": "http://schema.org/Book",
        "title": "Moby-Dick",
        "author": "Herman Melville",
        "identifier": "urn:isbn:978-3-16-148410-0",
        "language": "en",
        "subject": [{"name": "Whales"}]
      },
      "links": [
        {"rel": "self", "href": "/opds2/publication/1.json", "type": "application/opds-publication+json"},
        {"rel": "http://opds-spec.org/acquisition/open-access", "href": "/books/moby.epub", "type": "application/epub+zip", "properties": {"indirectAcquisition": [{"type": "x"}]}}
      ],
      "images": [{"href": "/covers/1.jpg", "type": "image/jpeg"}]
    },
    {
      "metadata": {"title": "Café 📚", "author": [{"name": "First Author", "links": []}, {"name": "Second"}]},
      "links": [{"rel": "http://opds-spec.org/acquisition/borrow", "href": "/loan", "type": "application/epub+zip"},
                {"rel": "http://opds-spec.org/acquisition", "href": "/b.txt", "type": "text/plain"}]
    }
  ],
  "groups": [
    {"metadata": {"title": "Featured"},
     "publications": [{"metadata": {"title": "In a group", "author": {"name": "G. Author"}},
                       "links": [{"rel": "http://opds-spec.org/acquisition", "href": "/g.epub", "type": "application/epub+zip"}]}]}
  ]
}"#;

#[test]
fn opds2_reads_navigation_publications_and_groups() {
    for piece in [1usize, 4, 31, 8192] {
        let feed = read_json_in_pieces(OPDS2, piece);
        assert_eq!(feed.title, "Example \"Library\"");
        assert_eq!(feed.next_href.as_deref(), Some("/opds2/home.json?page=2"));
        assert_eq!(
            feed.search_template.as_deref(),
            Some("/opds2/search{?query}")
        );
        let titles: Vec<&str> = feed.entries.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "New Publications",
                "Most Popular",
                "Moby-Dick",
                "Café 📚",
                "In a group"
            ]
        );
        assert!(feed.entries[0].is_section());
        assert_eq!(feed.entries[0].nav_href, "/opds2/new.json");
        let moby = &feed.entries[2];
        assert!(moby.is_book());
        assert_eq!(moby.author, "Herman Melville");
        assert_eq!(moby.id, "urn:isbn:978-3-16-148410-0");
        assert_eq!(moby.book_href, "/books/moby.epub");
        let cafe = &feed.entries[3];
        assert_eq!(cafe.author, "First Author");
        assert_eq!(cafe.book_format, Some(BookFormat::Text));
        assert_eq!(cafe.book_href, "/b.txt");
        assert_eq!(feed.entries[4].author, "G. Author");
    }
}

#[test]
fn reader_chosen_by_type_or_first_byte() {
    assert!(matches!(
        FeedReader::for_content("application/opds+json", b""),
        FeedReader::Json(_)
    ));
    assert!(matches!(
        FeedReader::for_content("", b"  {\"metadata\""),
        FeedReader::Json(_)
    ));
    assert!(matches!(
        FeedReader::for_content("application/atom+xml", b"{"),
        FeedReader::Xml(_)
    ));
}

#[test]
fn long_pages_are_cut() {
    let mut xml = String::from("<feed>");
    for i in 0..60 {
        xml.push_str(&format!(
            "<entry><title>Book {i}</title><link rel=\"subsection\" type=\"application/atom+xml\" href=\"/{i}\"/></entry>"
        ));
    }
    xml.push_str("</feed>");
    let feed = read_xml_in_pieces(&xml, 100);
    assert_eq!(feed.entries.len(), catalog::opds::MAX_ENTRIES);
    assert!(feed.truncated);
}

#[test]
fn user_catalogs_file() {
    use catalog::sources::*;
    let text = "\u{feff}# comment\n\nCalibre | http://192.168.1.20:8080/opds | piyush | p|w d\nhttps://wolnelektury.pl/opds/\nBad | ftp://x\nEq = https://a.org/opds?x=1\nStandard Ebooks | https://standardebooks.org/feeds/opds | me@example.com\n";
    let list = parse_user_catalogs(text);
    let names: Vec<&str> = list.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        ["Calibre", "wolnelektury.pl", "Eq", "Standard Ebooks"]
    );
    assert_eq!(list[0].user, "piyush");
    assert_eq!(list[0].password, "p|w d");
    assert_eq!(list[2].url, "https://a.org/opds?x=1");
    // The template is all comments.
    assert!(parse_user_catalogs(USER_CATALOGS_TEMPLATE).is_empty());

    // Standard Ebooks: patron line switches to the full catalog and is not
    // listed under My catalogs.
    assert_eq!(standard_ebooks_start(&list), STANDARD_EBOOKS_FULL);
    assert_eq!(standard_ebooks_start(&list[..3]), STANDARD_EBOOKS_NEW);
    assert_eq!(listed_catalogs(&list), 3);
    match start_page(Source::Mine, &list) {
        StartPage::Menu(feed) => assert_eq!(feed.entries.len(), 3),
        StartPage::Url(_) => panic!("menu expected"),
    }

    let creds = credentials(&list);
    assert_eq!(
        creds,
        vec![
            (
                "192.168.1.20".to_string(),
                "Basic cGl5dXNoOnB8dyBk".to_string()
            ),
            (
                "standardebooks.org".to_string(),
                "Basic bWVAZXhhbXBsZS5jb206".to_string()
            ),
        ]
    );

    // Round trip through the file format keeps sign-ins.
    let again = parse_user_catalogs(&format_user_catalogs(&list));
    assert_eq!(again, list);
}

#[test]
fn transfer_page_masks_and_keeps_passwords() {
    use catalog::sources::*;
    let stored = parse_user_catalogs("Calibre | http://h:8080/opds | u | secret\n");
    let json = catalogs_json(&stored);
    assert_eq!(
        json,
        r#"[{"name":"Calibre","url":"http://h:8080/opds","user":"u","password":"(saved)"}]"#
    );
    assert!(!json.contains("secret"));

    let mut edited = parse_catalog_form(
        "Calibre home\thttp://h:8080/opds\tu\t(saved)\nNew \"one\"\thttps://n.org/opds\t\t\n",
    )
    .unwrap();
    merge_saved_passwords(&mut edited, &stored);
    assert_eq!(edited[0].password, "secret");
    assert_eq!(edited[0].name, "Calibre home");
    assert_eq!(edited[1].user, "");
    assert!(catalogs_json(&edited).contains(r#""New \"one\"""#));

    // A changed user does not inherit the old password.
    let mut other = parse_catalog_form("C\thttp://h:8080/opds\tsomeone\t(saved)").unwrap();
    merge_saved_passwords(&mut other, &stored);
    assert_eq!(other[0].password, "");

    assert!(parse_catalog_form("X\tnot a url\t\t").is_err());
}

#[test]
fn basic_auth_header() {
    use catalog::http::base64;
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(
        base64(b"Aladdin:open sesame"),
        "QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
    );
    let u = parse("https://standardebooks.org/feeds/opds").unwrap();
    let req = build_get_request(&u, "*/*", Some("Basic Zm9v"));
    assert!(req.ends_with("Connection: close\r\nAuthorization: Basic Zm9v\r\n\r\n"));
}

#[test]
fn shelf_names_ledger_and_duplicates() {
    use catalog::shelf::*;
    let taken = |n: &str| n == "PRIDEAND.EPU" || n == "PRIDEAN1.EPU";
    assert_eq!(
        short_name("Pride and Prejudice", "EPUB", &taken).unwrap(),
        "PRIDEAN2.EPU"
    );
    assert_eq!(
        short_name("Война и мир", "TXT", &|_| false).unwrap(),
        "BOOK.TXT"
    );

    let line = ledger_line(
        "urn:gutenberg:1342:2",
        "Pride\tand Prejudice",
        "Austen, Jane",
        "PRIDEAND.EPU",
    );
    assert_eq!(
        line,
        "urn:gutenberg:1342:2\tPride and Prejudice\tAusten, Jane\tPRIDEAND.EPU\n"
    );
    let shelf = parse_ledger(&line);
    assert_eq!(shelf.len(), 1);
    let candidate = library::dedupe::BookKey::new(None, "Pride and Prejudice", "Jane Austen");
    assert!(candidate.matches(&shelf[0].key));

    assert!(same_title_only(
        "The Pride and Prejudice",
        "Pride and Prejudice"
    ));
    assert!(!same_title_only("Poems", "Poems"));
    assert_eq!(clip_title("Café au lait", 4), "Caf");
    assert_eq!(
        parse_titles("A.EPU\tA Book\nbad line\n\nB.TXT\tB"),
        vec![
            ("A.EPU".to_string(), "A Book".to_string()),
            ("B.TXT".to_string(), "B".to_string())
        ]
    );
}

#[test]
fn meta_refresh_finds_the_download_link() {
    // The shape of Standard Ebooks' thank-you page.
    let page = br#"<!DOCTYPE html><html><head><meta charset="utf-8"/>
<meta http-equiv="refresh" content="0; url=/ebooks/carolyn-wells/the-gold-bag/downloads/carolyn-wells_the-gold-bag.epub?download-token=ab12&amp;x=1" />
</head><body>Your Download Has Started!</body></html>"#;
    assert_eq!(
        meta_refresh_url(page).as_deref(),
        Some(
            "/ebooks/carolyn-wells/the-gold-bag/downloads/carolyn-wells_the-gold-bag.epub?download-token=ab12&x=1"
        )
    );
    assert_eq!(
        meta_refresh_url(b"<META HTTP-EQUIV='Refresh' CONTENT='5;URL=https://a.org/b.epub'>")
            .as_deref(),
        Some("https://a.org/b.epub")
    );
    assert_eq!(
        meta_refresh_url(b"<meta name=\"viewport\" content=\"width=device-width\">"),
        None
    );
    assert_eq!(meta_refresh_url(b"<html><body>Sign in</body></html>"), None);
    // Cut before the tag ends: wait for more of the page.
    assert_eq!(
        meta_refresh_url(b"<meta http-equiv=\"refresh\" content=\"0; url=/a"),
        None
    );
}
