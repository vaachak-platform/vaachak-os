// scheduler: main event loop, render pipeline, housekeeping, sleep
//
// EPD and SD share a single SPI bus via CriticalSectionDevice;
// during normal operation, all SD I/O completes before render()
// touches the EPD; during the DU/GC waveform (~400ms), the EPD
// charge pump drives pixels with no SPI commands, so the bus is
// free for SD I/O - busy_wait_with_background exploits this
// window to run background caching and housekeeping
//
// handle_input and poll_housekeeping are synchronous; they return
// a bool flag when the caller should enter_sleep (which is async
// because it renders a sleep screen via the EPD)
//
// sd_card_sleep sends cmd0 before deep sleep to reduce sd card
// idle current from ~150 uA to ~10 uA

use embassy_futures::select::{Either, select};
use embassy_time::{Duration, Ticker, with_timeout};
use log::info;

use super::app::{AppLayer, Redraw, Transition};
use super::screenshot::{self, ShotTarget};
use crate::vaachak_x4::x4_kernel::board::button::Button;
use crate::vaachak_x4::x4_kernel::drivers::battery;
use crate::vaachak_x4::x4_kernel::drivers::input::Event;
use crate::vaachak_x4::x4_kernel::drivers::strip::StripBuffer;
use crate::vaachak_x4::x4_kernel::kernel::tasks;

use crate::vaachak_x4::x4_kernel::ui::{free_stack_bytes, stack_high_water_mark};

use super::timing;

#[inline]
fn is_power_event(ev: Event) -> bool {
    matches!(
        ev,
        Event::Press(Button::Power) | Event::Release(Button::Power)
    )
}

// what the Power hold-back makes of one input event
enum PowerGate {
    // dispatch as usual
    Pass,
    // drop it (Power press held back, or released after a chord)
    Swallow,
    // Power released without a chord: dispatch the held-back tap now
    Tap,
    // another button pressed while Power is held
    Chord(Button),
}

impl super::Kernel {
    // Power opens the quick menu on press, which would put the menu into
    // every Power + Down screenshot. So Power is held back until release
    // and replayed as a tap then, unless a chord used it.
    fn gate_power(&mut self, ev: Event) -> PowerGate {
        match ev {
            Event::Press(Button::Power) => {
                self.power_pending = true;
                self.power_chord_used = false;
                PowerGate::Swallow
            }
            Event::PowerChord(b) => {
                if self.power_pending {
                    self.power_chord_used = true;
                }
                PowerGate::Chord(b)
            }
            Event::Release(Button::Power) => {
                let tap = self.power_pending && !self.power_chord_used;
                self.power_pending = false;
                self.power_chord_used = false;
                if tap {
                    PowerGate::Tap
                } else {
                    PowerGate::Swallow
                }
            }
            Event::LongPress(Button::Power) => {
                self.power_pending = false;
                self.power_chord_used = false;
                PowerGate::Pass
            }
            Event::Repeat(Button::Power) => PowerGate::Swallow,
            _ => PowerGate::Pass,
        }
    }

    fn on_power_chord(&mut self, b: Button) {
        if b == Button::VolDown {
            info!("input: Power + Down, screenshot requested");
            screenshot::request(ShotTarget::Sd);
        }
    }

    // render boot console to EPD; call before boot() to show
    // hardware init progress in the built-in mono font
    pub async fn show_boot_console(&mut self, console: &super::BootConsole) {
        let draw = |s: &mut StripBuffer| console.draw(s);
        self.epd
            .full_refresh_async(self.strip, &mut self.delay, &draw)
            .await;
    }

    // one-time boot: load caches, settings, render the home screen
    // Home-first flow: always enter Home on boot, even if an RTC session exists.
    // We still log the retained session so resume can be reintroduced later
    // without changing the sleep/save path.
    pub async fn boot<A: AppLayer>(&mut self, app_mgr: &mut A) {
        use super::rtc_session;

        self.bm_cache.ensure_loaded(&self.sd);

        if rtc_session::is_valid_session() {
            let session = rtc_session::load();
            info!(
                "boot: RTC session present (wake count {}), but Home-first flow skips auto-restore",
                session.wake_count()
            );
        } else {
            info!("boot: no RTC session (power-on or first boot)");
        }

        // load settings and initial app data before entering Home
        {
            let mut handle = self.handle();
            app_mgr.load_eager_settings(&mut handle);
            app_mgr.load_initial_state(&mut handle);
        }

        tasks::set_idle_timeout(app_mgr.system_settings().sleep_timeout);
        self.log_stats();

        // Explicit Home-first boot.
        app_mgr.enter_initial(&mut self.handle());

        {
            let draw = |s: &mut StripBuffer| app_mgr.draw(s);
            self.epd
                .full_refresh_async(self.strip, &mut self.delay, &draw)
                .await;
        }
        let _ = app_mgr.take_redraw();

        info!("ui ready.");
    }

    // event-driven main loop; never returns
    //
    // two genuine async suspension points in steady state:
    //   1. select(INPUT_EVENTS.receive(), work_ticker.next())
    //   2. EPD busy pin wait inside render()
    // everything between them is synchronous function calls
    pub async fn run<A: AppLayer>(&mut self, app_mgr: &mut A) -> ! {
        let mut work_ticker = Ticker::every(Duration::from_millis(timing::TICK_MS));

        loop {
            if app_mgr.needs_special_mode() {
                self.handle_special_mode(app_mgr).await;
                continue;
            }

            if let Some(target) = screenshot::SCREENSHOT_REQUEST.try_take() {
                self.take_screenshot(app_mgr, target).await;
            }
            self.clear_shot_note_when_due(app_mgr);

            // async point 1: wait for input or tick
            let hw_event = match select(tasks::INPUT_EVENTS.receive(), work_ticker.next()).await {
                Either::First(ev) => Some(ev),
                Either::Second(_) => None,
            };

            if let Some(ev) = hw_event {
                if matches!(ev, Event::LongPress(_)) {
                    info!("scheduler: received {:?}", ev);
                }
                if self.handle_input(ev, app_mgr) {
                    self.sleep_with_session(app_mgr, "power held").await;
                    continue;
                }
            }

            if app_mgr.needs_special_mode() {
                continue;
            }

            // SPI bus sharing invariant
            //
            // the EPD and SD card share a single SPI2 bus via
            // CriticalSectionDevice (RefCell under the hood).
            //
            //   1. background SD I/O runs here, before EPD access;
            //      interruptible by input so the user can navigate
            //      away during long-running caching operations
            //   2. poll_housekeeping may do SD I/O, also before render
            //   3. render() touches the EPD; during the waveform window
            //      busy_wait_with_background runs SD I/O because the
            //      EPD charge pump is driving pixels with no SPI commands
            //   4. no SD I/O outside these three sites
            //
            // when input arrives during run_background, the background
            // future is dropped. this is safe: partial chapter cache
            // writes leave ch_cached=false so the chapter is recached
            // on the next attempt
            let bg_input = {
                let mut handle = self.handle();
                match select(
                    app_mgr.run_background(&mut handle),
                    tasks::INPUT_EVENTS.receive(),
                )
                .await
                {
                    Either::First(()) => None,
                    Either::Second(ev) => Some(ev),
                }
            };

            if let Some(ev) = bg_input {
                if self.handle_input(ev, app_mgr) {
                    self.sleep_with_session(app_mgr, "power held").await;
                    continue;
                }

                if app_mgr.needs_special_mode() {
                    continue;
                }
            }

            if self.poll_housekeeping(app_mgr) {
                self.sleep_with_session(app_mgr, "idle timeout").await;
                continue;
            }

            if self.epd.rotation() != app_mgr.desired_display_rotation() {
                let _ = app_mgr.take_redraw();
                if self.render(app_mgr, Redraw::Full).await {
                    self.sleep_with_session(app_mgr, "power held").await;
                    continue;
                }
                continue;
            }

            if app_mgr.ctx_mut().render_ready() {
                let redraw = app_mgr.take_redraw();
                if self.render(app_mgr, redraw).await {
                    self.sleep_with_session(app_mgr, "power held").await;
                    continue;
                }
            }
        }
    }

    // delegate to app layer for modes that bypass normal dispatch
    // (e.g. wifi upload); kernel passes hardware resources through
    async fn handle_special_mode<A: AppLayer>(&mut self, app_mgr: &mut A) {
        app_mgr
            .run_special_mode(&mut self.epd, self.strip, &mut self.delay, &self.sd)
            .await;

        app_mgr.apply_transition(Transition::Pop, &mut self.handle());
        app_mgr.request_full_redraw();

        // the special mode read input itself; start the next Power press
        // clean and drop any screenshot asked for while it ran
        self.power_pending = false;
        self.power_chord_used = false;
        screenshot::SCREENSHOT_REQUEST.reset();
    }

    // returns true if caller should call enter_sleep
    //
    // note: the original async version called enter_sleep inline
    // on power-long-press and then fell through to dispatch_event
    // if sleep_deep somehow returned; this version correctly returns
    // early so the caller can enter_sleep and continue the loop
    fn handle_input<A: AppLayer>(&mut self, hw_event: Event, app_mgr: &mut A) -> bool {
        let _ = tasks::IDLE_SLEEP_DUE.try_take();

        match self.gate_power(hw_event) {
            PowerGate::Pass => {}
            PowerGate::Swallow => return false,
            PowerGate::Chord(b) => {
                self.on_power_chord(b);
                return false;
            }
            PowerGate::Tap => {
                self.dispatch_input(Event::Press(Button::Power), app_mgr);
                self.dispatch_input(Event::Release(Button::Power), app_mgr);
                return false;
            }
        }

        if hw_event == Event::LongPress(Button::Power) {
            info!("handle_input: LongPress(Power) detected, triggering sleep");
            return true;
        }

        self.dispatch_input(hw_event, app_mgr);
        false
    }

    fn dispatch_input<A: AppLayer>(&mut self, hw_event: Event, app_mgr: &mut A) {
        let suppressed_before = app_mgr.suppress_deferred_input();
        let transition = app_mgr.dispatch_event(hw_event, &mut *self.bm_cache);
        let power = is_power_event(hw_event);

        if transition != Transition::None {
            app_mgr.apply_transition(transition, &mut self.handle());
            // don't consume hold for power button - we still want LongPress for sleep
            if !power {
                tasks::request_hold_reset();
            }
        } else if app_mgr.suppress_deferred_input() != suppressed_before {
            // quick menu opened/closed; don't consume hold for power button
            if !power {
                tasks::request_hold_reset();
            }
        }
    }

    // shared housekeeping body: battery, sd probe, bookmark flush, stats
    fn poll_housekeeping_inner<A: AppLayer>(&mut self, app_mgr: &A) {
        if let Some(mv) = tasks::BATTERY_MV.try_take() {
            self.cached_battery_mv = mv;
        }

        if tasks::SD_CHECK_DUE.try_take().is_some() {
            self.sd_ok = self.sd.probe_ok();
        }

        if tasks::BOOKMARK_FLUSH_DUE.try_take().is_some() && self.bm_cache.is_dirty() {
            self.bm_cache.flush(&self.sd);
        }

        if tasks::STATUS_DUE.try_take().is_some() {
            self.log_stats();
            if app_mgr.settings_loaded() {
                tasks::set_idle_timeout(app_mgr.system_settings().sleep_timeout);
            }
        }
    }

    // returns true if idle sleep is due
    fn poll_housekeeping<A: AppLayer>(&mut self, app_mgr: &A) -> bool {
        self.poll_housekeeping_inner(app_mgr);
        tasks::IDLE_SLEEP_DUE.try_take().is_some()
    }

    // housekeeping without idle-sleep check; never sleep mid-refresh
    fn poll_housekeeping_waveform<A: AppLayer>(&mut self, app_mgr: &A) {
        self.poll_housekeeping_inner(app_mgr);
    }

    // partial refreshes use DU waveform (~400 ms); after ghost_clear_every
    // partials, a full GC refresh (~1.6 s) clears ghosting
    //
    // returns true if power-long-press arrived during the waveform and
    // the caller should enter sleep
    async fn render<A: AppLayer>(&mut self, app_mgr: &mut A, mut redraw: Redraw) -> bool {
        let desired_rotation = app_mgr.desired_display_rotation();
        if self.epd.rotation() != desired_rotation {
            self.epd.set_rotation(desired_rotation);
            esp_println::println!("reader-orientation=x4-reader-landscape-render-ok");
            redraw = Redraw::Full;
        }

        let mut sleep_requested = false;

        'render: {
            if let Redraw::Partial(r) = redraw {
                let ghost_clear_every = app_mgr.ghost_clear_every();

                if self.partial_refreshes < ghost_clear_every {
                    let r = r.align8();

                    let rs = {
                        let draw = |s: &mut StripBuffer| app_mgr.draw(s);
                        if self.red_stale {
                            self.epd.partial_phase1_bw_inv_red(
                                self.strip,
                                r.x,
                                r.y,
                                r.w,
                                r.h,
                                &mut self.delay,
                                &draw,
                            )
                        } else {
                            self.epd.partial_phase1_bw(
                                self.strip,
                                r.x,
                                r.y,
                                r.w,
                                r.h,
                                &mut self.delay,
                                &draw,
                            )
                        }
                    };

                    if let Some(rs) = rs {
                        self.epd.partial_start_du(&rs);
                        let (deferred, sleep) = self.busy_wait_with_background(app_mgr).await;
                        sleep_requested = sleep;

                        // skip phase 3 when content changed mid-DU or
                        // a deferred transition is queued (the screen
                        // will be redrawn immediately after); the next
                        // partial will use inv_red to compensate for
                        // the desynchronised RED RAM
                        if app_mgr.has_redraw() || deferred.is_some() {
                            app_mgr.ctx_mut().mark_dirty(r);
                            self.red_stale = true;
                            self.partial_refreshes += 1;
                        } else {
                            self.red_stale = false;
                            {
                                let draw = |s: &mut StripBuffer| app_mgr.draw(s);
                                self.epd.partial_phase3_sync(self.strip, &rs, &draw);
                            }
                            self.partial_refreshes += 1;
                            self.epd.power_off_async().await;
                        }

                        if let Some(transition) = deferred {
                            app_mgr.apply_transition(transition, &mut self.handle());
                        }

                        break 'render;
                    }

                    if !self.epd.needs_initial_refresh() {
                        break 'render;
                    }
                    info!("display: partial failed (initial refresh), promoting to full");
                } else {
                    info!("display: promoted partial to full (ghosting clear)");
                }
            }

            if matches!(redraw, Redraw::Full | Redraw::Partial(_)) {
                let loading_active_before_full_update = app_mgr.ctx_mut().loading_active();
                if matches!(redraw, Redraw::Full) {
                    {
                        let mut handle = self.handle();
                        app_mgr.pre_render_full_redraw(&mut handle).await;
                    }

                    match app_mgr.take_redraw() {
                        Redraw::None => {}
                        Redraw::Partial(_) | Redraw::Full => {
                            info!("display: coalesced transition redraw into full frame");
                        }
                    }

                    let desired_rotation = app_mgr.desired_display_rotation();
                    if self.epd.rotation() != desired_rotation {
                        self.epd.set_rotation(desired_rotation);
                    }
                }

                self.epd.power_off_async().await;

                self.log_stats();

                {
                    let draw = |s: &mut StripBuffer| app_mgr.draw(s);
                    self.epd
                        .write_full_frame(self.strip, &mut self.delay, &draw);
                }

                self.epd.start_full_update();

                let (deferred, sleep) = self.busy_wait_with_background(app_mgr).await;
                sleep_requested = sleep;

                self.epd.finish_full_update();

                // Single-pass transition redraw fix. Background work can queue a
                // dirty redraw while the EPD is busy with the full-update waveform.
                // For transition full frames, the final frame has already been
                // written before the waveform starts, so an immediate second
                // refresh produces a visible double-refresh with little value.
                // Drop that redraw here unless a deferred input transition is
                // about to be applied; the deferred transition will request its
                // own redraw below.
                let loading_cleared_during_full_update =
                    loading_active_before_full_update && !app_mgr.ctx_mut().loading_active();

                if matches!(redraw, Redraw::Full)
                    && deferred.is_none()
                    && app_mgr.has_redraw()
                    && !loading_cleared_during_full_update
                {
                    let dropped = app_mgr.take_redraw();
                    info!(
                        "display: single-pass transition dropped redraw queued during full update: {:?}",
                        dropped
                    );
                }

                self.partial_refreshes = 0;
                self.red_stale = false;

                if let Some(transition) = deferred {
                    app_mgr.apply_transition(transition, &mut self.handle());
                }
            }
        } // 'render

        sleep_requested
    }

    // collect input and run background work while EPD is busy refreshing
    //
    // during the DU/GC waveform the EPD charge pump drives pixels;
    // no SPI commands are sent, so the bus is free for SD I/O.
    // is_busy() is a sync GPIO read; no epd borrow is held across
    // any .await point, so self is fully available for handle() etc.
    //
    // run_background is wrapped in select so input interrupts long
    // background work (e.g. chapter caching). when the background
    // future is dropped mid-stream, partial cache writes are safe
    // because ch_cached stays false until the full write completes.
    // the TICK_MS timeout ensures is_busy is re-checked regularly
    // even during long background operations.
    //
    // first non-None transition wins; hold reset prevents the held
    // button from re-firing LongPress/Repeat for the waveform
    //
    // returns (deferred_transition, sleep_requested) so the caller
    // can enter sleep after the EPD finishes if power-long-press
    // arrived during the waveform
    async fn busy_wait_with_background<A: AppLayer>(
        &mut self,
        app_mgr: &mut A,
    ) -> (Option<Transition<A::Id>>, bool) {
        let mut deferred: Option<Transition<A::Id>> = None;
        let mut sleep_requested = false;

        loop {
            if !self.epd.is_busy() {
                break;
            }

            // run background, interruptible by input or tick timeout
            let ev = {
                let mut handle = self.handle();
                match select(
                    app_mgr.run_background(&mut handle),
                    with_timeout(
                        Duration::from_millis(timing::TICK_MS),
                        tasks::INPUT_EVENTS.receive(),
                    ),
                )
                .await
                {
                    Either::First(()) => None,
                    Either::Second(Ok(ev)) => Some(ev),
                    Either::Second(Err(_)) => None,
                }
            };

            if let Some(hw_event) = ev {
                let _ = tasks::IDLE_SLEEP_DUE.try_take();

                let events: [Option<Event>; 2] = match self.gate_power(hw_event) {
                    PowerGate::Pass => [Some(hw_event), None],
                    PowerGate::Swallow => [None, None],
                    PowerGate::Chord(b) => {
                        self.on_power_chord(b);
                        [None, None]
                    }
                    PowerGate::Tap => [
                        Some(Event::Press(Button::Power)),
                        Some(Event::Release(Button::Power)),
                    ],
                };

                for hw_event in events.into_iter().flatten() {
                    // power long-press triggers sleep after EPD finishes
                    if hw_event == Event::LongPress(Button::Power) {
                        info!("busy_wait: LongPress(Power) during waveform, will sleep after");
                        sleep_requested = true;
                        continue;
                    }

                    let suppressed_before = app_mgr.suppress_deferred_input();
                    if !suppressed_before {
                        let t = app_mgr.dispatch_event(hw_event, &mut *self.bm_cache);
                        let power = is_power_event(hw_event);

                        if t != Transition::None && deferred.is_none() {
                            deferred = Some(t);
                            if !power {
                                tasks::request_hold_reset();
                            }
                        } else if app_mgr.suppress_deferred_input() != suppressed_before && !power {
                            tasks::request_hold_reset();
                        }
                    }
                }
            }

            self.poll_housekeeping_waveform(app_mgr);
        }

        (deferred, sleep_requested)
    }

    // save session to RTC memory and enter deep sleep; call this
    // instead of enter_sleep directly to ensure session state is persisted
    async fn sleep_with_session<A: AppLayer>(&mut self, app_mgr: &mut A, reason: &str) {
        use super::rtc_session;

        // collect session state from app layer
        let mut session = rtc_session::RtcSession::zeroed();
        app_mgr.collect_session(&mut session);

        // increment wake count for debugging
        session.increment_wake_count();

        // save to RTC memory (will be valid on next wake)
        rtc_session::save(&session);
        info!("session: saved to RTC memory");

        self.enter_sleep(reason).await;
    }

    // flush bookmarks, render sleep screen, enter MCU deep sleep;
    // on real hardware this never returns (wake = full MCU reset)
    //
    // uses a custom sleep config that keeps RTC FAST memory powered
    // so session state survives the sleep cycle (~1-2µA extra)
    async fn enter_sleep(&mut self, reason: &str) {
        info!("{}: entering sleep...", reason);

        if self.bm_cache.is_dirty() {
            self.bm_cache.flush(&self.sd);
        }

        let sleep_bitmap_rendered = self.render_daily_sleep_bitmap().await;
        if !sleep_bitmap_rendered {
            self.epd
                .full_refresh_async(self.strip, &mut self.delay, &|s: &mut StripBuffer| {
                    use crate::vaachak_x4::x4_apps::apps::widgets::bitmap_label::BitmapLabel;
                    use crate::vaachak_x4::x4_kernel::board::SCREEN_W;
                    use crate::vaachak_x4::x4_kernel::ui::{Alignment, Region};
                    let title = crate::vaachak_x4::x4_apps::fonts::ui_heading_font_fixed();
                    let hint = crate::vaachak_x4::x4_apps::fonts::chrome_font();
                    let _ = BitmapLabel::new(
                        Region::new(0, 360, SCREEN_W, title.line_height),
                        "Sleeping",
                        title,
                    )
                    .alignment(Alignment::Center)
                    .semibold()
                    .draw(s);
                    let _ = BitmapLabel::new(
                        Region::new(0, 368 + title.line_height, SCREEN_W, hint.line_height),
                        crate::vaachak_x4::ui::ui_metrics::by_board_str(
                            "Press the power button to wake",
                            "Press OK to wake",
                        ),
                        hint,
                    )
                    .alignment(Alignment::Center)
                    .draw(s);
                })
                .await;
            esp_println::println!("display: fallback sleep screen rendered");
        }

        self.sd_card_sleep();

        self.epd.enter_deep_sleep();
        esp_println::println!("display: deep sleep mode 1");

        self.wait_for_power_button_release_before_sleep();

        // board-specific: wake source, pin holds, RTC FAST retention.
        // never returns; wake is a full MCU reset
        crate::vaachak_x4::x4_kernel::board::enter_deep_sleep();
    }

    async fn render_daily_sleep_bitmap(&mut self) -> bool {
        use super::sleep_bitmap::{self, SleepImageMode};
        use core::cell::Cell;
        use embassy_time::Instant;

        let total_start = Instant::now();

        let mode_start = Instant::now();
        let mode = sleep_bitmap::read_sleep_image_mode(&self.sd);
        esp_println::println!(
            "sleep image: mode={} mode_read_ms={}",
            mode.name(),
            mode_start.elapsed().as_millis()
        );

        match mode {
            SleepImageMode::RandomFolder => {}
        }

        let bmp_decode_ms = Cell::new(0u64);
        let resolve_start = Instant::now();
        let Some(info) = sleep_bitmap::resolve_sleep_bitmap_for_mode_timed(
            &self.sd,
            mode,
            super::uptime_secs(),
            &bmp_decode_ms,
        ) else {
            esp_println::println!(
                "sleep image: no valid bitmap found mode={} resolve_ms={} bmp_decode_ms={} total_ms={}",
                mode.name(),
                resolve_start.elapsed().as_millis(),
                bmp_decode_ms.get(),
                total_start.elapsed().as_millis()
            );
            return false;
        };

        let cache_key = sleep_bitmap::sleep_bitmap_cache_hint_for_info(&info);
        esp_println::println!(
            "sleep image: bitmap resolved mode={} resolve_ms={} bmp_decode_ms={} cache_key={}",
            mode.name(),
            resolve_start.elapsed().as_millis(),
            bmp_decode_ms.get(),
            cache_key
        );

        let bmp_prefetch_ms = Cell::new(0u64);
        let prefetched =
            sleep_bitmap::prefetch_sleep_bitmap_timed(&self.sd, &info, &bmp_prefetch_ms);
        if prefetched.is_some() {
            esp_println::println!(
                "sleep image: bitmap prefetched mode={} bmp_prefetch_ms={}",
                mode.name(),
                bmp_prefetch_ms.get()
            );
        } else {
            esp_println::println!(
                "sleep image: prefetch unavailable mode={} bmp_prefetch_ms={} fallback=streaming",
                mode.name(),
                bmp_prefetch_ms.get()
            );
        }

        let bmp_draw_ms = Cell::new(0u64);
        let ok = Cell::new(true);
        let sd = &self.sd;
        let epd_start = Instant::now();

        match mode {
            SleepImageMode::RandomFolder => {
                self.epd
                    .full_refresh_async(self.strip, &mut self.delay, &|s: &mut StripBuffer| {
                        let drawn = if let Some(bitmap) = prefetched.as_ref() {
                            sleep_bitmap::draw_prefetched_sleep_bitmap_strip_timed(
                                bitmap,
                                s,
                                &bmp_draw_ms,
                            )
                        } else {
                            sleep_bitmap::draw_sleep_bitmap_strip_timed(sd, &info, s, &bmp_draw_ms)
                        };
                        if !drawn {
                            ok.set(false);
                        }
                    })
                    .await;
            }
        }

        let epd_refresh_ms = epd_start.elapsed().as_millis();
        if ok.get() {
            esp_println::println!(
                "display: sleep bitmap rendered mode={} bmp_prefetch_ms={} bmp_draw_ms={} bmp_decode_ms={} epd_refresh_ms={} total_ms={}",
                mode.name(),
                bmp_prefetch_ms.get(),
                bmp_draw_ms.get(),
                bmp_decode_ms.get(),
                epd_refresh_ms,
                total_start.elapsed().as_millis()
            );
        } else {
            esp_println::println!(
                "display: sleep bitmap render failed mode={} bmp_prefetch_ms={} bmp_draw_ms={} bmp_decode_ms={} epd_refresh_ms={} total_ms={}",
                mode.name(),
                bmp_prefetch_ms.get(),
                bmp_draw_ms.get(),
                bmp_decode_ms.get(),
                epd_refresh_ms,
                total_start.elapsed().as_millis()
            );
        }
        ok.get()
    }

    fn wait_for_power_button_release_before_sleep(&mut self) {
        use embedded_hal::delay::DelayNs;

        const RELEASE_POLL_MS: u32 = 10;
        const RELEASE_SETTLE_MS: u32 = 120;

        if crate::vaachak_x4::x4_kernel::board::power_button_is_low() {
            log::info!("sleep: waiting for power button release before deep sleep");
        }

        while crate::vaachak_x4::x4_kernel::board::power_button_is_low() {
            self.delay.delay_ms(RELEASE_POLL_MS);
        }

        self.delay.delay_ms(RELEASE_SETTLE_MS);
        log::info!("sleep: power button released; entering deep sleep");
    }

    // send cmd0 to put sd card into idle/sleep state;
    // reduces sd current from ~150 µa to ~10 µa during deep sleep.
    // call after all sd i/o is done and before epd sleep-screen render
    fn sd_card_sleep(&self) {
        // the X4's chip select needs the trait; esp-hal's Output on the
        // Sticky has the methods built in
        #[cfg(feature = "board-x4")]
        use embedded_hal::digital::OutputPin;

        self.sd.flush_and_close();

        critical_section::with(|cs| {
            let bus_ref = crate::vaachak_x4::x4_kernel::board::SPI_BUS_REF
                .borrow(cs)
                .get();
            let mut cs_pin = crate::vaachak_x4::x4_kernel::board::SD_CS_SLEEP.borrow_ref_mut(cs);

            if let (Some(bus_ref), Some(pin)) = (bus_ref, cs_pin.as_mut()) {
                let mut bus: core::cell::RefMut<'_, _> = bus_ref.borrow(cs).borrow_mut();
                // 80 clocks cs high (sd spec: card ready for command)
                let _ = bus.write(&[0xFF; 10]);
                let _ = pin.set_low();
                // cmd0 (GO_IDLE_STATE) with valid crc
                let _ = bus.write(&[0x40, 0x00, 0x00, 0x00, 0x00, 0x95]);
                let _ = bus.write(&[0xFF]);
                let _ = pin.set_high();
            }
        });
    }

    // redraw the current screen into a BMP on the card or over USB
    async fn take_screenshot<A: AppLayer>(&mut self, app_mgr: &mut A, target: ShotTarget) {
        use crate::vaachak_x4::x4_kernel::drivers::storage;
        use embassy_time::Instant;
        use screenshot::{SHOTS_DIR, SHOTS_PARENT_DIR};

        let started = Instant::now();
        let rotation = self.epd.rotation();
        let panel = self.epd.panel_rotation();
        let (width, height) = screenshot::logical_size(rotation);
        let epd = &self.epd;
        let transform = |x, y, w, h| epd.transform_region(x, y, w, h);
        let draw = |s: &mut StripBuffer| app_mgr.draw(s);

        match target {
            ShotTarget::Usb => {
                let mut out = screenshot::UsbShotWriter::new();
                esp_println::println!(
                    "SHOT-BEGIN {} {} {}",
                    width,
                    height,
                    screenshot::bmp_file_len(width, height)
                );
                let _ = screenshot::capture::<_, _, _, ()>(
                    self.strip,
                    rotation,
                    panel,
                    transform,
                    &draw,
                    &mut |data| {
                        out.write(data);
                        Ok(())
                    },
                );
                out.finish();
                esp_println::println!("SHOT-END {} {}", out.total, out.sum);
                esp_println::println!(
                    "cmd: shot usb {}x{} in {} ms",
                    width,
                    height,
                    started.elapsed().as_millis()
                );
            }
            ShotTarget::Sd => {
                if !self.sd_ok {
                    esp_println::println!("cmd: shot error no SD card");
                    self.show_shot_note(app_mgr, "No SD card for the screenshot")
                        .await;
                    return;
                }
                let _ = storage::ensure_dir_in_dir(&self.sd, SHOTS_PARENT_DIR, SHOTS_DIR);
                let Some((n, name)) = screenshot::next_free_name(&self.sd, self.next_shot) else {
                    esp_println::println!("cmd: shot error SHOTS folder is full");
                    self.show_shot_note(app_mgr, "Screenshots folder is full")
                        .await;
                    return;
                };
                let name_str = core::str::from_utf8(&name).unwrap_or("SHOT0000.BMP");
                let sd = &self.sd;
                let mut first = true;
                let result = screenshot::capture(
                    self.strip,
                    rotation,
                    panel,
                    transform,
                    &draw,
                    &mut |data| {
                        let r = if first {
                            storage::write_file_in_subdir(
                                sd,
                                SHOTS_PARENT_DIR,
                                SHOTS_DIR,
                                name_str,
                                data,
                            )
                        } else {
                            storage::append_file_in_subdir(
                                sd,
                                SHOTS_PARENT_DIR,
                                SHOTS_DIR,
                                name_str,
                                data,
                            )
                        };
                        first = false;
                        r
                    },
                );

                match result {
                    Ok(()) => {
                        self.next_shot = n + 1;
                        esp_println::println!(
                            "cmd: shot saved /{}/{}/{} in {} ms",
                            SHOTS_PARENT_DIR,
                            SHOTS_DIR,
                            name_str,
                            started.elapsed().as_millis()
                        );
                        let mut note = *b"Screenshot saved: SHOT0000";
                        note[18..26].copy_from_slice(&name[..8]);
                        let note = core::str::from_utf8(&note).unwrap_or("Screenshot saved");
                        self.show_shot_note(app_mgr, note).await;
                    }
                    Err(e) => {
                        esp_println::println!("cmd: shot error write failed {:?}", e);
                        let _ = storage::delete_file_in_subdir(
                            &self.sd,
                            SHOTS_PARENT_DIR,
                            SHOTS_DIR,
                            name_str,
                        );
                        self.show_shot_note(app_mgr, "Screenshot could not be saved")
                            .await;
                    }
                }
            }
        }
    }

    // short boxed note near the bottom of the screen, drawn over the
    // current app with one partial refresh; the run loop clears it
    async fn show_shot_note<A: AppLayer>(&mut self, app_mgr: &mut A, text: &str) {
        use crate::vaachak_x4::x4_apps::apps::widgets::bitmap_label::BitmapLabel;
        use crate::vaachak_x4::x4_kernel::ui::{Alignment, Region};
        use embassy_time::{Instant, Timer};
        use embedded_graphics_core::draw_target::DrawTarget;
        use embedded_graphics_core::pixelcolor::BinaryColor;

        const NOTE_SHOW_MS: u64 = 2500;

        let (width, height) = screenshot::logical_size(self.epd.rotation());
        let font = crate::vaachak_x4::x4_apps::fonts::chrome_font();
        let box_w = 360u16.min(width - 16);
        let box_h = font.line_height + 28;
        let region = Region::new(
            (width - box_w) / 2,
            height.saturating_sub(box_h + 96),
            box_w,
            box_h,
        )
        .align8();

        let draw = |s: &mut StripBuffer| {
            app_mgr.draw(s);
            let outer = region.to_rect();
            let inner = Region::new(region.x + 3, region.y + 3, region.w - 6, region.h - 6);
            let _ = s.fill_solid(&outer, BinaryColor::On);
            let _ = s.fill_solid(&inner.to_rect(), BinaryColor::Off);
            let _ = BitmapLabel::new(
                Region::new(
                    region.x,
                    region.y + (region.h - font.line_height) / 2,
                    region.w,
                    font.line_height,
                ),
                text,
                font,
            )
            .alignment(Alignment::Center)
            .draw(s);
        };

        let rs = if self.red_stale {
            self.epd.partial_phase1_bw_inv_red(
                self.strip,
                region.x,
                region.y,
                region.w,
                region.h,
                &mut self.delay,
                &draw,
            )
        } else {
            self.epd.partial_phase1_bw(
                self.strip,
                region.x,
                region.y,
                region.w,
                region.h,
                &mut self.delay,
                &draw,
            )
        };

        let Some(rs) = rs else {
            return;
        };
        self.epd.partial_start_du(&rs);
        while self.epd.is_busy() {
            Timer::after(embassy_time::Duration::from_millis(timing::TICK_MS)).await;
        }
        self.epd.partial_phase3_sync(self.strip, &rs, &draw);
        self.red_stale = false;
        self.partial_refreshes += 1;
        self.epd.power_off_async().await;

        self.shot_note = Some((
            region,
            Instant::now() + embassy_time::Duration::from_millis(NOTE_SHOW_MS),
        ));
    }

    fn clear_shot_note_when_due<A: AppLayer>(&mut self, app_mgr: &mut A) {
        if let Some((region, due)) = self.shot_note
            && embassy_time::Instant::now() >= due
        {
            self.shot_note = None;
            app_mgr.ctx_mut().mark_dirty(region);
        }
    }

    pub fn log_stats(&self) {
        let stats = esp_alloc::HEAP.stats();
        let bat_pct = battery::battery_percentage(self.cached_battery_mv);
        let uptime = super::uptime_secs();
        let mins = (uptime / 60) % 60;
        let hrs = uptime / 3600;

        info!(
            "stats: heap {}/{}K peak {}K | stack free {}K hwm {}K | bat {}% {}.{}V | up {}:{:02} | SD:{}",
            stats.current_usage / 1024,
            stats.size / 1024,
            stats.max_usage / 1024,
            free_stack_bytes() / 1024,
            stack_high_water_mark() / 1024,
            bat_pct,
            self.cached_battery_mv / 1000,
            (self.cached_battery_mv % 1000) / 100,
            hrs,
            mins,
            if self.sd_ok { "ok" } else { "--" },
        );
    }
}
