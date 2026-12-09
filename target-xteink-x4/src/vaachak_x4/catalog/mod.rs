//! Get books: Project Gutenberg, Standard Ebooks and any OPDS catalog the
//! reader lists on the card. Pure parts (URLs, HTTP framing, OPDS readers,
//! catalog lists, download names) are host-tested in
//! `tests/catalog_host_tests.rs`; `net` and `mode` need the device.

pub mod http;
pub mod mode;
pub mod net;
pub mod opds;
pub mod shelf;
pub mod sources;
pub mod url;
