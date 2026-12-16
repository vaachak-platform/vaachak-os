// Get books > catalog screens: browse an OPDS catalog, search it, and save
// books to the card. Runs as a network special mode like Wi-Fi Transfer:
// Wi-Fi is on only while a catalog is open and is shut down on the way out.

use alloc::string::String;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};
use core::fmt::Write as _;

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_net::Stack;
use embassy_time::{Duration, Instant, Timer};
use embedded_graphics::pixelcolor::BinaryColor;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::PrimitiveStyle;
use esp_hal::delay::Delay;
use esp_radio::wifi::{ClientConfig, Config, ModeConfig};
use log::info;

use crate::vaachak_x4::library::dedupe::BookKey;
use crate::vaachak_x4::ui::crossink_internal;
use crate::vaachak_x4::ui::ui_metrics::TWO_LINE_ROW_H;
use crate::vaachak_x4::x4_apps::apps::widgets::text_keyboard::{self, TextKeyboardAction};
use crate::vaachak_x4::x4_apps::fonts;
use crate::vaachak_x4::x4_apps::ui::{ButtonFeedback, Region};
use crate::vaachak_x4::x4_kernel::board::action::{Action, ActionEvent, ButtonMapper};
use crate::vaachak_x4::x4_kernel::board::{Epd, SCREEN_H, SCREEN_W};
use crate::vaachak_x4::x4_kernel::drivers::sdcard::SdStorage;
use crate::vaachak_x4::x4_kernel::drivers::storage;
use crate::vaachak_x4::x4_kernel::drivers::strip::StripBuffer;
use crate::vaachak_x4::x4_kernel::kernel::config::WifiConfig;
use crate::vaachak_x4::x4_kernel::kernel::tasks;

use super::net::{self, NetBuffers, NetError};
use super::opds::{Entry, Feed, FeedReader};
use super::shelf::{self, ShelfBook};
use super::sources::{self, Source, StartPage};
use super::url;

/// Which catalog Get books opened (`Source::index`), set by Home before it
/// pushes `AppId::Catalog`.
/// Set when a book was saved, so Library opens when the catalog closes.
pub static OPEN_LIBRARY: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(false);
pub static SELECTED_SOURCE: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

const ACCEPT_FEED: &str = "application/atom+xml;profile=opds-catalog, application/opds+json;q=0.9, application/atom+xml;q=0.8, application/xml;q=0.5, */*;q=0.1";
const ACCEPT_BOOK: &str = "application/epub+zip, text/plain;q=0.8, */*;q=0.1";
const HISTORY_MAX: usize = 8;
const WRITE_CHUNK: usize = 8192;
/// Longest wait for the internet clock when a catalog opens.
const CLOCK_SYNC_SECS: u64 = 5;
/// How much of a web page sent in place of a book is searched for a
/// meta refresh.
const SNIFF_MAX: usize = 16 * 1024;
/// Meta refresh hops followed for one download.
const MAX_PAGE_HOPS: u8 = 2;
const SEARCH_MAX: usize = 60;
const LEDGER_READ_MAX: usize = 16 * 1024;
const WIFI_TIMEOUT_SECS: u64 = 20;
const PROGRESS_EVERY_MS: u64 = 4000;

/// Where a page came from, to reload it when the reader goes back.
#[derive(Clone)]
enum PageSource {
    Menu(Feed),
    Url(String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Search,
    Entry(usize),
    More,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    List,
    Search,
    Message,
}

struct Page {
    source: PageSource,
    /// URL the page's links are relative to ("" for built-in menus).
    base: String,
    feed: Feed,
    on_card: Vec<bool>,
    selected: usize,
}

struct Session<'a> {
    source: Source,
    sd: &'a SdStorage,
    bufs: NetBuffers,
    page: Option<Page>,
    history: Vec<Page>,
    view: View,
    /// Note shown under the list, or the body of the message view.
    note: &'static str,
    note_detail: String,
    /// What OK does on the message view: retry this page source.
    retry: Option<PageSource>,
    query: String,
    kb_layout: u8,
    kb_index: u8,
    shelf: Vec<ShelfBook>,
    card_titles: Vec<(String, String)>,
    /// Saved sign-ins: (host, Authorization header value).
    creds: Vec<(String, String)>,
    /// A new page is up: use a full refresh to clear ghosting.
    fresh_page: bool,
}

pub struct CatalogScreen<'a> {
    pub epd: &'a mut Epd,
    pub strip: &'a mut StripBuffer,
    pub delay: &'a mut Delay,
    pub bumps: &'a ButtonFeedback,
}

fn mapper(swap: bool) -> ButtonMapper {
    let mut m = ButtonMapper::new();
    m.set_swap(swap);
    m
}

async fn next_event(mapper: &ButtonMapper) -> ActionEvent {
    let hw = tasks::INPUT_EVENTS.receive().await;
    mapper.map_event(hw)
}

fn is_back(ev: ActionEvent) -> bool {
    matches!(
        ev,
        ActionEvent::Press(Action::Back) | ActionEvent::LongPress(Action::Back)
    )
}

async fn wait_back(mapper: &ButtonMapper) {
    loop {
        if is_back(next_event(mapper).await) {
            return;
        }
    }
}

pub async fn run_catalog_mode(
    wifi: esp_hal::peripherals::WIFI<'static>,
    screen: &mut CatalogScreen<'_>,
    sd: &SdStorage,
    wifi_cfg: &WifiConfig,
    source: Source,
    swap_buttons: bool,
) {
    OPEN_LIBRARY.store(false, core::sync::atomic::Ordering::Relaxed);
    let mapper = mapper(swap_buttons);
    let title = source.title();

    // Saved catalogs and sign-ins (Standard Ebooks patrons, My catalogs).
    // An empty My catalogs needs no Wi-Fi to say so.
    let user_catalogs = load_user_catalogs(sd);
    if source == Source::Mine && sources::listed_catalogs(&user_catalogs) == 0 {
        show_message(
            screen,
            title,
            "No catalogs added yet",
            "Add OPDS catalog addresses on the Catalogs tab of Wi-Fi Transfer, or in VAACHAK/CATALOGS.TXT on the SD card, one per line, like: Calibre | http://192.168.1.20:8080/opds",
            crate::vaachak_x4::ui::ui_metrics::by_board_str("Press Back to leave.", "Swipe in from the left edge to leave."),
            true,
        )
        .await;
        wait_back(&mapper).await;
        return;
    }

    if !wifi_cfg.has_credentials() || wifi_cfg.password().is_empty() {
        show_message(
            screen,
            title,
            "No Wi-Fi network saved yet",
            "Open Settings > Wi-Fi networks and join your network first. Then come back here.",
            crate::vaachak_x4::ui::ui_metrics::by_board_str(
                "Press Back to leave.",
                "Swipe in from the left edge to leave.",
            ),
            true,
        )
        .await;
        wait_back(&mapper).await;
        return;
    }

    let mut msg = String::new();
    let _ = write!(msg, "Connecting to {}...", wifi_cfg.ssid());
    show_message(
        screen,
        title,
        &msg,
        "Wi-Fi stays on only while this catalog is open.",
        crate::vaachak_x4::ui::ui_metrics::by_board_str(
            "Press Back to cancel.",
            "Swipe in from the left edge to cancel.",
        ),
        true,
    )
    .await;

    let fail = |what: &'static str| what;
    let radio = match esp_radio::init() {
        Ok(r) => r,
        Err(e) => {
            info!("catalog: radio init failed: {:?}", e);
            return fail_and_wait(
                screen,
                &mapper,
                title,
                fail(crate::vaachak_x4::ui::ui_metrics::by_board_str(
                    "The Wi-Fi radio did not start. Press Back, then try again.",
                    "The Wi-Fi radio did not start. Swipe back, then try again.",
                )),
            )
            .await;
        }
    };
    let (mut wifi_ctrl, interfaces) = match esp_radio::wifi::new(&radio, wifi, Config::default()) {
        Ok(pair) => pair,
        Err(e) => {
            info!("catalog: wifi::new failed: {:?}", e);
            return fail_and_wait(
                screen,
                &mapper,
                title,
                crate::vaachak_x4::ui::ui_metrics::by_board_str(
                    "The Wi-Fi radio did not start. Press Back, then try again.",
                    "The Wi-Fi radio did not start. Swipe back, then try again.",
                ),
            )
            .await;
        }
    };
    let client_cfg = ClientConfig::default()
        .with_ssid(String::from(wifi_cfg.ssid()))
        .with_password(String::from(wifi_cfg.password()));
    if wifi_ctrl
        .set_config(&ModeConfig::Client(client_cfg))
        .is_err()
    {
        return fail_and_wait(
            screen,
            &mapper,
            title,
            "The saved Wi-Fi settings could not be used. Join the network again in Settings.",
        )
        .await;
    }
    let joined = match select(
        async {
            wifi_ctrl.start_async().await.map_err(|_| ())?;
            wifi_ctrl.connect_async().await.map_err(|_| ())
        },
        select(
            Timer::after(Duration::from_secs(WIFI_TIMEOUT_SECS)),
            wait_back(&mapper),
        ),
    )
    .await
    {
        Either::First(r) => r.is_ok(),
        Either::Second(Either::Second(())) => {
            let _ = wifi_ctrl.stop_async().await;
            return;
        }
        Either::Second(Either::First(())) => false,
    };
    if !joined {
        let _ = wifi_ctrl.stop_async().await;
        return fail_and_wait(
            screen,
            &mapper,
            title,
            "Could not join the network. Check the password in Settings > Wi-Fi networks.",
        )
        .await;
    }

    let net_config = embassy_net::Config::dhcpv4(Default::default());
    let seed = {
        let rng = esp_hal::rng::Rng::new();
        (u64::from(rng.random()) << 32) | u64::from(rng.random())
    };
    let mut resources = embassy_net::StackResources::<4>::new();
    let (stack, mut runner) = embassy_net::new(interfaces.sta, net_config, &mut resources, seed);

    let session = async {
        let got_ip = match select(
            stack.wait_config_up(),
            select(
                Timer::after(Duration::from_secs(WIFI_TIMEOUT_SECS)),
                wait_back(&mapper),
            ),
        )
        .await
        {
            Either::First(()) => true,
            Either::Second(Either::Second(())) => return,
            Either::Second(Either::First(())) => false,
        };
        if !got_ip {
            fail_and_wait(
                screen,
                &mapper,
                title,
                "The router gave no network address. Restart the router or try again later.",
            )
            .await;
            return;
        }
        // Set the clock once per power-on, so the books saved now are
        // dated and Library can list them first. A few seconds at most.
        let now = crate::vaachak_x4::x4_kernel::kernel::wake::uptime_secs();
        if crate::vaachak_x4::network::time_status::ram_local_time(now).is_none() {
            use crate::vaachak_x4::network::network_time;
            if let Either::First(Ok(result)) = select(
                network_time::sync_existing_stack(stack),
                Timer::after(Duration::from_secs(CLOCK_SYNC_SECS)),
            )
            .await
            {
                let saved = network_time::save_time_result_to_sd(
                    sd,
                    result,
                    crate::vaachak_x4::x4_kernel::kernel::wake::uptime_secs(),
                    "catalog",
                );
                info!("catalog: clock set, saved={}", saved);
            }
        }
        info!("catalog: heap before buffers: {}", esp_alloc::HEAP.stats());
        let Some(bufs) = NetBuffers::try_new() else {
            fail_and_wait(screen, &mapper, title, NetError::Memory.message()).await;
            return;
        };
        let (shelf, card_titles) = load_card_books(sd);
        let mut session = Session {
            source,
            sd,
            bufs,
            page: None,
            history: Vec::new(),
            view: View::List,
            note: "",
            note_detail: String::new(),
            retry: None,
            query: String::new(),
            kb_layout: text_keyboard::LAYOUT_LOWER,
            kb_index: text_keyboard::default_index(),
            shelf,
            card_titles,
            creds: sources::credentials(&user_catalogs),
            fresh_page: true,
        };
        session.run(stack, screen, &mapper, &user_catalogs).await;
    };

    match select(runner.run(), session).await {
        Either::First(_) => {}
        Either::Second(()) => {}
    }
    let _ = wifi_ctrl.disconnect_async().await;
    let _ = wifi_ctrl.stop_async().await;
    Timer::after(Duration::from_millis(50)).await;
    info!("catalog: Wi-Fi off");
}

async fn fail_and_wait(
    screen: &mut CatalogScreen<'_>,
    mapper: &ButtonMapper,
    title: &str,
    text: &str,
) {
    show_message(
        screen,
        title,
        "Could not connect",
        text,
        crate::vaachak_x4::ui::ui_metrics::by_board_str(
            "Press Back to leave.",
            "Swipe in from the left edge to leave.",
        ),
        false,
    )
    .await;
    wait_back(mapper).await;
}

pub fn load_user_catalogs(sd: &SdStorage) -> Vec<sources::UserCatalog> {
    match storage::file_size_in_x4(sd, sources::USER_CATALOGS_FILE) {
        Ok(_) => sources::parse_user_catalogs(&read_x4_text(
            sd,
            sources::USER_CATALOGS_FILE,
            sources::USER_CATALOGS_MAX_BYTES,
        )),
        Err(_) => {
            // First visit: leave an example file to edit.
            let _ = storage::write_in_x4(
                sd,
                sources::USER_CATALOGS_FILE,
                sources::USER_CATALOGS_TEMPLATE.as_bytes(),
            );
            Vec::new()
        }
    }
}

/// Reads a whole small file from /VAACHAK, up to `max` bytes.
fn read_x4_text(sd: &SdStorage, name: &str, max: usize) -> String {
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    let mut offset = 0u32;
    while out.len() < max {
        match storage::read_chunk_in_x4(sd, name, offset, &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                offset += n as u32;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn load_card_books(sd: &SdStorage) -> (Vec<ShelfBook>, Vec<(String, String)>) {
    let shelf = shelf::parse_ledger(&read_x4_text(sd, shelf::LEDGER_FILE, LEDGER_READ_MAX));
    let titles = shelf::parse_titles(&read_x4_text(sd, storage::TITLES_FILE, LEDGER_READ_MAX));
    // Keep only books whose file is still on the card.
    let shelf = shelf
        .into_iter()
        .filter(|b| storage::file_size(sd, &b.file).is_ok())
        .collect();
    (shelf, titles)
}

impl Session<'_> {
    fn on_card(&self, entry: &Entry) -> bool {
        let id = if entry.id.is_empty() {
            None
        } else {
            Some(entry.id.as_str())
        };
        let key = BookKey::new(id, &entry.title, &entry.author);
        if self.shelf.iter().any(|b| key.matches(&b.key)) {
            return true;
        }
        self.card_titles
            .iter()
            .any(|(_, t)| shelf::same_title_only(&entry.title, t))
    }

    fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        let Some(page) = self.page.as_ref() else {
            return rows;
        };
        if page.feed.search_template.is_some() || page.feed.search_description.is_some() {
            rows.push(Row::Search);
        }
        rows.extend((0..page.feed.entries.len()).map(Row::Entry));
        if page.feed.next_href.is_some() {
            rows.push(Row::More);
        }
        rows
    }

    async fn run(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
        user_catalogs: &[sources::UserCatalog],
    ) {
        let start = match sources::start_page(self.source, user_catalogs) {
            StartPage::Menu(feed) => PageSource::Menu(feed),
            StartPage::Url(u) => PageSource::Url(u),
        };
        if !self.open(stack, screen, mapper, start, false).await {
            return;
        }
        loop {
            let full = core::mem::take(&mut self.fresh_page);
            self.draw(screen, full).await;
            let ev = next_event(mapper).await;
            let keep_going = match self.view {
                View::List => self.on_list_event(stack, screen, mapper, ev).await,
                View::Search => self.on_search_event(stack, screen, mapper, ev).await,
                View::Message => self.on_message_event(stack, screen, mapper, ev).await,
            };
            if !keep_going {
                return;
            }
        }
    }

    /// Loads and shows a page. `push` keeps the current one for Back.
    /// Returns false when the reader backed out of the very first page.
    async fn open(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
        source: PageSource,
        push: bool,
    ) -> bool {
        let (feed, base) = match &source {
            PageSource::Menu(feed) => (Ok(feed.clone()), String::new()),
            PageSource::Url(u) => {
                show_message(
                    screen,
                    self.source.title(),
                    "Loading...",
                    "",
                    crate::vaachak_x4::ui::ui_metrics::by_board_str(
                        "Press Back to stop.",
                        "Swipe in from the left edge to stop.",
                    ),
                    false,
                )
                .await;
                (self.fetch_feed(stack, mapper, u).await, u.clone())
            }
        };
        match feed {
            Ok(feed) => {
                let on_card = feed.entries.iter().map(|e| self.on_card(e)).collect();
                let page = Page {
                    source,
                    base,
                    feed,
                    on_card,
                    selected: 0,
                };
                if let Some(old) = self.page.replace(page)
                    && push
                {
                    if self.history.len() >= HISTORY_MAX {
                        self.history.remove(0);
                    }
                    self.history.push(old);
                }
                self.view = View::List;
                self.note = "";
                self.fresh_page = true;
                true
            }
            Err(NetError::Stopped) => self.page.is_some(),
            Err(e) => {
                self.view = View::Message;
                self.note = e.message();
                self.retry = Some(source);
                true
            }
        }
    }

    async fn fetch_feed(
        &mut self,
        stack: Stack<'_>,
        mapper: &ButtonMapper,
        url: &str,
    ) -> Result<Feed, NetError> {
        let content_type = RefCell::new(String::new());
        let reader: RefCell<Option<FeedReader>> = RefCell::new(None);
        let mut on_head = |head: &super::http::ResponseHead| {
            *content_type.borrow_mut() = head.content_type.clone()
        };
        let mut on_body = |bytes: &[u8]| {
            let mut r = reader.borrow_mut();
            r.get_or_insert_with(|| FeedReader::for_content(&content_type.borrow(), bytes))
                .feed_bytes(bytes);
            true
        };
        let fetch = net::get(
            stack,
            &mut self.bufs,
            &self.creds,
            url,
            ACCEPT_FEED,
            &mut on_head,
            &mut on_body,
        );
        match select(fetch, wait_back(mapper)).await {
            Either::First(Ok(())) => {}
            Either::First(Err(e)) => return Err(e),
            Either::Second(()) => return Err(NetError::Stopped),
        }
        let feed = reader
            .into_inner()
            .map(FeedReader::finish)
            .ok_or(NetError::BadReply)?;
        info!(
            "catalog: page '{}' with {} rows",
            feed.title,
            feed.entries.len()
        );
        Ok(feed)
    }

    fn go_back(&mut self) -> bool {
        match self.history.pop() {
            Some(prev) => {
                self.page = Some(prev);
                self.view = View::List;
                self.note = "";
                self.fresh_page = true;
                true
            }
            None => false,
        }
    }

    async fn on_list_event(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
        ev: ActionEvent,
    ) -> bool {
        let rows = self.rows();
        let Some(page) = self.page.as_mut() else {
            return false;
        };
        let visible = visible_rows(page.feed.title.is_empty());
        match ev {
            ActionEvent::Press(Action::Back) | ActionEvent::LongPress(Action::Back) => {
                return self.go_back();
            }
            ActionEvent::Press(Action::Next) | ActionEvent::Repeat(Action::Next) => {
                if !rows.is_empty() {
                    page.selected = (page.selected + 1) % rows.len();
                }
                self.note = "";
            }
            ActionEvent::Press(Action::Prev) | ActionEvent::Repeat(Action::Prev) => {
                if !rows.is_empty() {
                    page.selected = (page.selected + rows.len() - 1) % rows.len();
                }
                self.note = "";
            }
            ActionEvent::Press(Action::NextJump) | ActionEvent::Repeat(Action::NextJump) => {
                page.selected = (page.selected + visible).min(rows.len().saturating_sub(1));
                self.note = "";
            }
            ActionEvent::Press(Action::PrevJump) | ActionEvent::Repeat(Action::PrevJump) => {
                page.selected = page.selected.saturating_sub(visible);
                self.note = "";
            }
            ActionEvent::Press(Action::Select) => {
                let Some(row) = rows.get(page.selected).copied() else {
                    return true;
                };
                match row {
                    Row::Search => {
                        self.view = View::Search;
                        self.kb_layout = text_keyboard::LAYOUT_LOWER;
                        self.kb_index = text_keyboard::default_index();
                    }
                    Row::More => {
                        let next = page.feed.next_href.clone().unwrap_or_default();
                        if let Some(url) = url::resolve(&page.base, &next) {
                            // "More" replaces the page; Back still returns
                            // to the page before the list.
                            self.open(stack, screen, mapper, PageSource::Url(url), false)
                                .await;
                        }
                    }
                    Row::Entry(i) => {
                        let entry = page.feed.entries[i].clone();
                        let base = page.base.clone();
                        if entry.is_book() {
                            if page.on_card.get(i).copied().unwrap_or(false) {
                                self.note = "Already on your card. Find it in Library.";
                            } else {
                                self.download(stack, screen, mapper, &entry, &base, i).await;
                                if OPEN_LIBRARY.load(core::sync::atomic::Ordering::Relaxed) {
                                    return false;
                                }
                            }
                        } else if let Some(url) = url::resolve(&base, &entry.nav_href)
                            .or_else(|| url::parse(&entry.nav_href).map(|_| entry.nav_href.clone()))
                        {
                            self.open(stack, screen, mapper, PageSource::Url(url), true)
                                .await;
                        }
                    }
                }
            }
            _ => {}
        }
        true
    }

    async fn on_message_event(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
        ev: ActionEvent,
    ) -> bool {
        match ev {
            ActionEvent::Press(Action::Select) => {
                if let Some(source) = self.retry.take() {
                    let push = false;
                    let had_page = self.page.is_some();
                    let ok = self.open(stack, screen, mapper, source, push).await;
                    if !ok && !had_page {
                        return false;
                    }
                } else if self.page.is_some() {
                    self.view = View::List;
                }
                true
            }
            ev if is_back(ev) => {
                self.retry = None;
                if self.page.is_some() {
                    self.view = View::List;
                    self.note = "";
                    true
                } else {
                    false
                }
            }
            _ => true,
        }
    }

    async fn on_search_event(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
        ev: ActionEvent,
    ) -> bool {
        match ev {
            ActionEvent::Press(Action::Back) => {
                self.view = View::List;
            }
            ActionEvent::LongPress(Action::Select) => {
                self.query.pop();
            }
            ActionEvent::Press(Action::Next) | ActionEvent::Repeat(Action::Next) => {
                self.kb_index = text_keyboard::move_vertical(self.kb_layout, self.kb_index, 1);
            }
            ActionEvent::Press(Action::Prev) | ActionEvent::Repeat(Action::Prev) => {
                self.kb_index = text_keyboard::move_vertical(self.kb_layout, self.kb_index, -1);
            }
            ActionEvent::Press(Action::NextJump) | ActionEvent::Repeat(Action::NextJump) => {
                self.kb_index = text_keyboard::move_horizontal(self.kb_layout, self.kb_index, 1);
            }
            ActionEvent::Press(Action::PrevJump) | ActionEvent::Repeat(Action::PrevJump) => {
                self.kb_index = text_keyboard::move_horizontal(self.kb_layout, self.kb_index, -1);
            }
            ActionEvent::Press(Action::Select) => {
                match text_keyboard::activate(self.kb_layout, self.kb_index) {
                    TextKeyboardAction::Insert(ch) => {
                        if self.query.len() < SEARCH_MAX {
                            self.query.push(ch as char);
                        }
                    }
                    TextKeyboardAction::Space => {
                        if !self.query.is_empty() && self.query.len() < SEARCH_MAX {
                            self.query.push(' ');
                        }
                    }
                    TextKeyboardAction::Delete => {
                        self.query.pop();
                    }
                    TextKeyboardAction::Clear => self.query.clear(),
                    TextKeyboardAction::ToggleCase => {
                        let next = if self.kb_layout == text_keyboard::LAYOUT_UPPER {
                            text_keyboard::LAYOUT_LOWER
                        } else {
                            text_keyboard::LAYOUT_UPPER
                        };
                        (self.kb_layout, self.kb_index) =
                            text_keyboard::switch_layout(self.kb_layout, next, self.kb_index);
                    }
                    TextKeyboardAction::ToggleSymbols => {
                        let next = if self.kb_layout == text_keyboard::LAYOUT_SYMBOLS {
                            text_keyboard::LAYOUT_LOWER
                        } else {
                            text_keyboard::LAYOUT_SYMBOLS
                        };
                        (self.kb_layout, self.kb_index) =
                            text_keyboard::switch_layout(self.kb_layout, next, self.kb_index);
                    }
                    TextKeyboardAction::Done => {
                        if self.query.trim().is_empty() {
                            self.note = "Type a title or an author first.";
                        } else {
                            self.search(stack, screen, mapper).await;
                        }
                    }
                    TextKeyboardAction::None => {}
                }
            }
            _ => {}
        }
        true
    }

    async fn search(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
    ) {
        let Some(page) = self.page.as_ref() else {
            return;
        };
        let base = page.base.clone();
        let mut template = page.feed.search_template.clone();
        if template.is_none()
            && let Some(osd) = page.feed.search_description.clone()
            && let Some(osd_url) = url::resolve(&base, &osd)
        {
            show_message(
                screen,
                self.source.title(),
                "Searching...",
                "",
                crate::vaachak_x4::ui::ui_metrics::by_board_str(
                    "Press Back to stop.",
                    "Swipe in from the left edge to stop.",
                ),
                false,
            )
            .await;
            match self.fetch_feed(stack, mapper, &osd_url).await {
                Ok(desc) => {
                    template = desc
                        .search_template
                        .and_then(|t| url::resolve(&osd_url, &t).or(Some(t)));
                    // Remember it for the next search on this page.
                    if let Some(page) = self.page.as_mut() {
                        page.feed.search_template = template.clone();
                    }
                }
                Err(NetError::Stopped) => return,
                Err(e) => {
                    self.view = View::Message;
                    self.note = e.message();
                    return;
                }
            }
        }
        let Some(template) = template else {
            self.view = View::List;
            self.note = "This catalog has no search.";
            return;
        };
        let filled = url::fill_search_template(&template, &self.query);
        let Some(target) = url::resolve(&base, &filled) else {
            self.view = View::Message;
            self.note = NetError::BadAddress.message();
            return;
        };
        self.open(stack, screen, mapper, PageSource::Url(target), true)
            .await;
        if self.view == View::List
            && let Some(page) = self.page.as_ref()
            && page.feed.entries.is_empty()
        {
            self.note = "No books found. Try fewer or other words.";
        }
    }

    async fn download(
        &mut self,
        stack: Stack<'_>,
        screen: &mut CatalogScreen<'_>,
        mapper: &ButtonMapper,
        entry: &Entry,
        base: &str,
        index: usize,
    ) {
        let Some(format) = entry.book_format else {
            return;
        };
        let Some(mut href) = url::resolve(base, &entry.book_href) else {
            self.note = NetError::BadAddress.message();
            return;
        };
        let sd = self.sd;
        let Some(file) = shelf::short_name(&entry.title, format.extension(), &|n| {
            storage::file_size(sd, n).is_ok()
        }) else {
            self.view = View::Message;
            self.note = "Too many books with this name are on the card.";
            return;
        };
        info!("catalog: saving '{}' as {}", entry.title, file);
        net::PHASE.store(0, core::sync::atomic::Ordering::Relaxed);
        // The progress screen is drawn with partial refreshes; clear its
        // ghost when the list comes back, however the download ends.
        self.fresh_page = true;

        let received = Cell::new(0u32);
        let total = Cell::new(entry.book_size.unwrap_or(0));
        let card_failed = Cell::new(false);
        let not_a_book = Cell::new(false);
        let started = Cell::new(false);
        // A web page in place of the book is read (up to SNIFF_MAX) for a
        // meta refresh that starts the real download.
        let sniff: RefCell<Vec<u8>> = RefCell::new(Vec::new());
        let refresh: RefCell<Option<String>> = RefCell::new(None);
        let mut pending: Vec<u8> = Vec::new();
        if pending.try_reserve_exact(WRITE_CHUNK).is_err() {
            self.view = View::Message;
            self.note = NetError::Memory.message();
            return;
        }
        let flush = |pending: &mut Vec<u8>| -> bool {
            if pending.is_empty() {
                return true;
            }
            let ok = if started.get() {
                storage::append_root_file(sd, &file, pending).is_ok()
            } else {
                started.set(true);
                storage::write_file(sd, &file, pending).is_ok()
            };
            pending.clear();
            ok
        };

        let pending_cell = RefCell::new(pending);
        let mut on_head = |head: &super::http::ResponseHead| {
            if let Some(len) = head.content_length {
                total.set(len);
            }
        };
        let mut on_body = |bytes: &[u8]| {
            // An EPUB is a zip file ("PK"); anything else is usually an
            // error or sign-in page sent with a 200, or a thank-you page
            // that moves on to the file with a meta refresh.
            if not_a_book.get()
                || (received.get() == 0
                    && format == super::opds::BookFormat::Epub
                    && bytes.first() != Some(&b'P'))
            {
                not_a_book.set(true);
                let mut page = sniff.borrow_mut();
                let room = SNIFF_MAX.saturating_sub(page.len());
                let take = room.min(bytes.len());
                if page.try_reserve(take).is_err() {
                    return false;
                }
                page.extend_from_slice(&bytes[..take]);
                if let Some(next) = super::http::meta_refresh_url(&page) {
                    *refresh.borrow_mut() = Some(next);
                    return false;
                }
                return take == bytes.len() && page.len() < SNIFF_MAX;
            }
            received.set(received.get().saturating_add(bytes.len() as u32));
            let mut p = pending_cell.borrow_mut();
            let mut rest = bytes;
            while !rest.is_empty() {
                let room = WRITE_CHUNK - p.len();
                let n = room.min(rest.len());
                p.extend_from_slice(&rest[..n]);
                rest = &rest[n..];
                if p.len() >= WRITE_CHUNK && !flush(&mut p) {
                    card_failed.set(true);
                    return false;
                }
            }
            true
        };
        let mut current = core::mem::take(&mut href);
        let mut hops = 0u8;
        let result = loop {
            let fetch = net::get(
                stack,
                &mut self.bufs,
                &self.creds,
                &current,
                ACCEPT_BOOK,
                &mut on_head,
                &mut on_body,
            );
            let title = entry.title.as_str();
            let progress = async {
                let mut last = Instant::now();
                loop {
                    show_progress(
                        screen,
                        self.source.title(),
                        title,
                        received.get(),
                        total.get(),
                    )
                    .await;
                    let wait = Duration::from_millis(PROGRESS_EVERY_MS)
                        .checked_sub(last.elapsed())
                        .unwrap_or(Duration::from_millis(500));
                    Timer::after(wait).await;
                    last = Instant::now();
                }
            };
            let result = match select3(fetch, progress, wait_back(mapper)).await {
                Either3::First(r) => r,
                Either3::Second(()) => Err(NetError::Stopped),
                Either3::Third(()) => Err(NetError::Stopped),
            };
            let next = refresh.borrow_mut().take();
            match next {
                Some(next) if hops < MAX_PAGE_HOPS && not_a_book.get() && !started.get() => {
                    let Some(resolved) = url::resolve(&current, &next) else {
                        break result;
                    };
                    info!("catalog: page moves on to {}", resolved);
                    hops += 1;
                    current = resolved;
                    not_a_book.set(false);
                    received.set(0);
                    sniff.borrow_mut().clear();
                    net::PHASE.store(0, core::sync::atomic::Ordering::Relaxed);
                }
                _ => break result,
            }
        };
        drop(sniff);
        let mut pending = pending_cell.into_inner();
        let result = match result {
            Ok(()) if received.get() == 0 => Err(NetError::BadReply),
            Ok(()) => {
                if flush(&mut pending) {
                    Ok(())
                } else {
                    card_failed.set(true);
                    Err(NetError::Stopped)
                }
            }
            Err(e) => Err(e),
        };

        match result {
            Ok(()) => {
                let clipped = shelf::clip_title(&entry.title, shelf::TITLE_BYTES);
                let _ = storage::save_title(sd, &file, clipped);
                let _ = storage::note_added(sd, &file);
                let line = shelf::ledger_line(&entry.id, &entry.title, &entry.author, &file);
                let _ = storage::append_file_in_dir(
                    sd,
                    storage::X4_DIR,
                    shelf::LEDGER_FILE,
                    line.as_bytes(),
                );
                let id = if entry.id.is_empty() {
                    None
                } else {
                    Some(entry.id.as_str())
                };
                self.shelf.push(ShelfBook {
                    key: BookKey::new(id, &entry.title, &entry.author),
                    file: file.clone(),
                });
                if let Some(page) = self.page.as_mut()
                    && let Some(flag) = page.on_card.get_mut(index)
                {
                    *flag = true;
                }
                // The same book may be listed on pages kept for Back.
                for page in self.history.iter_mut() {
                    for (i, e) in page.feed.entries.iter().enumerate() {
                        if e.title == entry.title && e.author == entry.author {
                            page.on_card[i] = true;
                        }
                    }
                }
                info!("catalog: saved {} ({} bytes)", file, received.get());
                OPEN_LIBRARY.store(true, core::sync::atomic::Ordering::Relaxed);
                self.view = View::List;
                self.note = "Saved to your card. Find it in Library.";
            }
            Err(e) => {
                if started.get() {
                    let _ = storage::delete_file(sd, &file);
                }
                if not_a_book.get() {
                    self.view = View::Message;
                    self.note = "The catalog sent a web page instead of the book. It may need an account. Try another book or try later.";
                } else if card_failed.get() {
                    self.view = View::Message;
                    self.note =
                        "The book could not be saved. The SD card may be full or not inserted.";
                } else if e == NetError::Stopped {
                    self.view = View::List;
                    self.note = "Download stopped.";
                } else {
                    self.view = View::Message;
                    self.note = e.message();
                }
            }
        }
    }

    async fn draw(&self, screen: &mut CatalogScreen<'_>, full: bool) {
        let rows = self.rows();
        let draw = |s: &mut StripBuffer| {
            clear(s);
            crossink_internal::draw_header(s, self.source.title(), "Wi-Fi on");
            match self.view {
                View::Message => {
                    let y = crossink_internal::draw_empty_state(
                        s,
                        crossink_internal::BODY_TOP,
                        "Something went wrong",
                        "",
                    );
                    let y = crossink_internal::draw_wrapped(
                        s,
                        y + 8,
                        crossink_internal::BODY_BOTTOM,
                        self.note,
                        fonts::ui_body_font_fixed(),
                        crate::vaachak_x4::x4_apps::apps::widgets::bitmap_label::BitmapTextWeight::Regular,
                    );
                    let hint = if self.retry.is_some() {
                        "OK tries again. Back goes back."
                    } else {
                        "OK or Back goes back."
                    };
                    crossink_internal::draw_note_box(s, y + crossink_internal::BLOCK_GAP, &[hint]);
                }
                View::Search => self.draw_search(s),
                View::List => self.draw_list(s, &rows),
            }
            screen.bumps.draw(s);
        };
        if full {
            screen
                .epd
                .full_refresh_async(screen.strip, screen.delay, &draw)
                .await;
        } else {
            screen
                .epd
                .partial_refresh_async(screen.strip, screen.delay, 0, 0, SCREEN_W, SCREEN_H, &draw)
                .await;
        }
    }

    fn draw_list(&self, s: &mut StripBuffer, rows: &[Row]) {
        let Some(page) = self.page.as_ref() else {
            return;
        };
        let mut top = crossink_internal::BODY_TOP;
        if !page.feed.title.is_empty() {
            let label = shelf::clip_title(&page.feed.title, 48);
            top = crossink_internal::draw_section_label(s, top, label);
        }
        let visible = visible_rows(page.feed.title.is_empty());
        if rows.is_empty() {
            crossink_internal::draw_empty_state(
                s,
                top,
                "Nothing here",
                "This catalog page has no books the reader can open.",
            );
            return;
        }
        let first = (page.selected / visible) * visible;
        let mut detail = String::new();
        for (slot, row_idx) in (first..rows.len().min(first + visible)).enumerate() {
            let selected = row_idx == page.selected;
            detail.clear();
            let title: &str = match rows[row_idx] {
                Row::Search => {
                    detail.push_str("Find books by title or author");
                    "Search"
                }
                Row::More => {
                    detail.push_str("Show the next page");
                    "More"
                }
                Row::Entry(i) => {
                    let e = &page.feed.entries[i];
                    detail.push_str(&e.author);
                    let on_card = page.on_card.get(i).copied().unwrap_or(false);
                    if on_card {
                        if !detail.is_empty() {
                            detail.push_str(" · ");
                        }
                        detail.push_str("On card");
                    } else if let Some(format) = e.book_format {
                        if !detail.is_empty() {
                            detail.push_str(" · ");
                        }
                        detail.push_str(match format {
                            super::opds::BookFormat::Epub => "EPUB",
                            super::opds::BookFormat::Text => "Text",
                        });
                        if let Some(size) = e.book_size.filter(|&n| n > 0) {
                            let _ = write!(detail, ", {}", human_size(size));
                        }
                    }
                    &e.title
                }
            };
            let region = crossink_internal::two_line_row_region(top, slot);
            crossink_internal::draw_two_line_item(s, region, title, &detail, selected);
        }
        if !self.note.is_empty() {
            crossink_internal::draw_hint_line(s, self.note);
        } else if page.feed.truncated {
            crossink_internal::draw_hint_line(s, "Showing the first 40 on this page.");
        }
    }

    fn draw_search(&self, s: &mut StripBuffer) {
        let mut y = crossink_internal::BODY_TOP;
        let shown = if self.query.is_empty() {
            "Title or author"
        } else {
            self.query.as_str()
        };
        y = crossink_internal::draw_info_row(s, y, "Search", shown);
        let kb_h = text_keyboard::TEXT_KEYBOARD_LARGE_HEIGHT;
        text_keyboard::draw(
            s,
            Region::new(
                crossink_internal::BODY_X,
                y + 16,
                crossink_internal::BODY_W,
                kb_h,
            ),
            self.kb_layout,
            self.kb_index,
            fonts::ui_body_font_fixed(),
            fonts::chrome_font(),
        );
        let note = if self.note.is_empty() {
            crate::vaachak_x4::ui::ui_metrics::by_board_str(
                "Arrows move. OK types. Hold OK deletes. Done searches.",
                "Swipe to move. OK types. Long tap deletes. Done searches.",
            )
        } else {
            self.note
        };
        crossink_internal::draw_hint_line(s, note);
    }
}

fn visible_rows(no_label: bool) -> usize {
    let label_h = if no_label {
        0
    } else {
        fonts::chrome_font().line_height + 4
    };
    let top = crossink_internal::BODY_TOP + label_h;
    // Leave room for the one-line note above the footer.
    let bottom =
        crossink_internal::BODY_BOTTOM.saturating_sub(fonts::chrome_font().line_height + 12);
    (usize::from(bottom.saturating_sub(top)) / usize::from(TWO_LINE_ROW_H)).max(1)
}

fn human_size(bytes: u32) -> String {
    let mut s = String::new();
    if bytes >= 1024 * 1024 {
        let tenths = bytes / (1024 * 1024 / 10);
        let _ = write!(s, "{}.{} MB", tenths / 10, tenths % 10);
    } else {
        let _ = write!(s, "{} KB", bytes.div_ceil(1024));
    }
    s
}

fn clear(s: &mut StripBuffer) {
    Region::new(0, 0, SCREEN_W, SCREEN_H)
        .to_rect()
        .into_styled(PrimitiveStyle::with_fill(BinaryColor::Off))
        .draw(s)
        .unwrap();
}

async fn show_message(
    screen: &mut CatalogScreen<'_>,
    title: &str,
    heading: &str,
    text: &str,
    hint: &str,
    full: bool,
) {
    let draw = |s: &mut StripBuffer| {
        clear(s);
        crossink_internal::draw_header(s, title, "");
        let mut y =
            crossink_internal::draw_empty_state(s, crossink_internal::BODY_TOP, heading, "");
        if !text.is_empty() {
            y = crossink_internal::draw_wrapped(
                s,
                y + 8,
                crossink_internal::BODY_BOTTOM,
                text,
                fonts::ui_body_font_fixed(),
                crate::vaachak_x4::x4_apps::apps::widgets::bitmap_label::BitmapTextWeight::Regular,
            );
        }
        if !hint.is_empty() {
            crossink_internal::draw_note_box(s, y + crossink_internal::BLOCK_GAP, &[hint]);
        }
        screen.bumps.draw(s);
    };
    if full {
        screen
            .epd
            .full_refresh_async(screen.strip, screen.delay, &draw)
            .await;
    } else {
        screen
            .epd
            .partial_refresh_async(screen.strip, screen.delay, 0, 0, SCREEN_W, SCREEN_H, &draw)
            .await;
    }
}

async fn show_progress(
    screen: &mut CatalogScreen<'_>,
    source_title: &str,
    book: &str,
    received: u32,
    total: u32,
) {
    let pct = if total > 0 {
        ((u64::from(received) * 100) / u64::from(total)).min(100) as u8
    } else {
        0
    };
    let mut line = String::new();
    let phase = net::PHASE.load(core::sync::atomic::Ordering::Relaxed);
    if received == 0 && phase < net::PHASE_BODY {
        let _ = write!(line, "{}", net::phase_text(phase));
    } else {
        let _ = write!(line, "{} received", human_size(received));
        if total > 0 {
            let _ = write!(line, " of {}", human_size(total));
        }
    }
    let draw = |s: &mut StripBuffer| {
        clear(s);
        crossink_internal::draw_header(s, source_title, "Wi-Fi on");
        let y = crossink_internal::draw_empty_state(
            s,
            crossink_internal::BODY_TOP,
            "Getting book",
            book,
        );
        let panel = Region::new(
            crossink_internal::BODY_X,
            y + crossink_internal::BLOCK_GAP,
            crossink_internal::BODY_W,
            fonts::chrome_font().line_height + 10,
        );
        crossink_internal::draw_loading_panel(s, panel, &line, pct);
        crossink_internal::draw_note_box(
            s,
            panel.y + panel.h + crossink_internal::BLOCK_GAP,
            &[crate::vaachak_x4::ui::ui_metrics::by_board_str(
                "Press Back to stop.",
                "Swipe in from the left edge to stop.",
            )],
        );
        screen.bumps.draw(s);
    };
    screen
        .epd
        .partial_refresh_async(screen.strip, screen.delay, 0, 0, SCREEN_W, SCREEN_H, &draw)
        .await;
}
