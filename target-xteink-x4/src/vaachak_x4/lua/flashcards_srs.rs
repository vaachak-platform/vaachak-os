// Spaced repetition for the Flashcards app (SM-2).
//
// Each topic keeps its review state in `TOPICS/<TOPIC>/PROGRESS.TXT`, one
// line per card keyed by a hash of the card's front and back, so editing or
// reordering the cards file keeps the progress of unchanged cards:
//
// ```text
// V1 day=20431 newday=20431 new=7
// 1a2b3c4d 3 15 250 20446 0
// ```
//
// Card lines are `key reps interval ease_x100 due_day lapses`. Days are
// whole days: the Unix day from a synced clock, or a session counter when
// the device has no live clock (each topic opened counts as one day).

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

pub const FLASHCARDS_PROGRESS_FILE: &str = "PROGRESS.TXT";
/// Largest `PROGRESS.TXT` the app reads; about 600 cards.
pub const FLASHCARDS_PROGRESS_BUF_LEN: usize = 16384;
/// New cards introduced per topic per day.
pub const FLASHCARDS_NEW_PER_DAY: u16 = 20;
/// Most cards in one study queue.
pub const FLASHCARDS_MAX_QUEUE: usize = 512;

const DEFAULT_EASE: u16 = 250;
const MIN_EASE: u16 = 130;
const MAX_INTERVAL: u32 = 36500;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

impl Grade {
    /// SM-2 response quality, 0 to 5.
    pub const fn quality(self) -> u8 {
        match self {
            Self::Again => 1,
            Self::Hard => 3,
            Self::Good => 4,
            Self::Easy => 5,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Again => "Again",
            Self::Hard => "Hard",
            Self::Good => "Good",
            Self::Easy => "Easy",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CardState {
    pub key: u32,
    pub reps: u16,
    pub interval: u16,
    pub ease: u16,
    pub due: u32,
    pub lapses: u16,
}

impl CardState {
    pub const fn new(key: u32) -> Self {
        Self {
            key,
            reps: 0,
            interval: 0,
            ease: DEFAULT_EASE,
            due: 0,
            lapses: 0,
        }
    }

    /// Applies one SM-2 review on `today` and returns the new state.
    pub fn review(self, grade: Grade, today: u32) -> Self {
        let q = grade.quality() as i32;
        let mut next = self;
        let miss = 5 - q;
        let ease = self.ease as i32 + (10 - miss * (8 + miss * 2));
        next.ease = ease.max(MIN_EASE as i32) as u16;
        if q < 3 {
            next.reps = 0;
            next.interval = 0;
            next.lapses = self.lapses.saturating_add(1);
            next.due = today;
            return next;
        }
        let interval = match self.reps {
            0 => 1,
            1 => 6,
            _ => {
                let base = (self.interval.max(1)) as u32;
                (base * next.ease as u32 + 50) / 100
            }
        };
        let interval = interval.clamp(1, MAX_INTERVAL);
        next.reps = self.reps.saturating_add(1);
        next.interval = interval as u16;
        next.due = today.saturating_add(interval);
        next
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Progress {
    /// Last study day used for this topic.
    pub day: u32,
    /// Day that `new_seen` counts for.
    pub new_day: u32,
    /// New cards first studied on `new_day`.
    pub new_seen: u16,
    pub cards: Vec<CardState>,
}

impl Progress {
    pub fn parse(text: &str) -> Self {
        let mut progress = Self::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Some(header) = line.strip_prefix("V1") {
                for part in header.split_whitespace() {
                    let Some((key, value)) = part.split_once('=') else {
                        continue;
                    };
                    let Ok(value) = value.parse::<u32>() else {
                        continue;
                    };
                    match key {
                        "day" => progress.day = value,
                        "newday" => progress.new_day = value,
                        "new" => progress.new_seen = value.min(u16::MAX as u32) as u16,
                        _ => {}
                    }
                }
                continue;
            }
            if let Some(state) = parse_card_line(line) {
                match progress.index_of(state.key) {
                    Some(i) => progress.cards[i] = state,
                    None => progress.cards.push(state),
                }
            }
        }
        progress
    }

    pub fn serialize(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(
            out,
            "V1 day={} newday={} new={}",
            self.day, self.new_day, self.new_seen
        );
        for card in &self.cards {
            let _ = writeln!(
                out,
                "{:08x} {} {} {} {} {}",
                card.key, card.reps, card.interval, card.ease, card.due, card.lapses
            );
        }
        out
    }

    pub fn index_of(&self, key: u32) -> Option<usize> {
        self.cards.iter().position(|card| card.key == key)
    }

    pub fn get(&self, key: u32) -> Option<CardState> {
        self.index_of(key).map(|i| self.cards[i])
    }

    /// New cards still allowed on `today`.
    pub fn new_left(&self, today: u32) -> u16 {
        if self.new_day == today {
            FLASHCARDS_NEW_PER_DAY.saturating_sub(self.new_seen)
        } else {
            FLASHCARDS_NEW_PER_DAY
        }
    }

    /// Records a review of the card with `key` and returns its new state.
    pub fn grade(&mut self, key: u32, grade: Grade, today: u32) -> CardState {
        let (index, was_new) = match self.index_of(key) {
            Some(i) => (i, false),
            None => {
                self.cards.push(CardState::new(key));
                (self.cards.len() - 1, true)
            }
        };
        if was_new {
            if self.new_day != today {
                self.new_day = today;
                self.new_seen = 0;
            }
            self.new_seen = self.new_seen.saturating_add(1);
        }
        let next = self.cards[index].review(grade, today);
        self.cards[index] = next;
        next
    }

    /// Drops state for cards no longer in the topic.
    pub fn retain_keys(&mut self, keys: &[u32]) {
        self.cards.retain(|card| keys.contains(&card.key));
    }
}

fn parse_card_line(line: &str) -> Option<CardState> {
    let mut parts = line.split_whitespace();
    let key = u32::from_str_radix(parts.next()?, 16).ok()?;
    let reps = parts.next()?.parse().ok()?;
    let interval = parts.next()?.parse().ok()?;
    let ease: u16 = parts.next()?.parse().ok()?;
    let due = parts.next()?.parse().ok()?;
    let lapses = parts.next().and_then(|v| v.parse().ok()).unwrap_or(0);
    Some(CardState {
        key,
        reps,
        interval,
        ease: ease.max(MIN_EASE),
        due,
        lapses,
    })
}

/// FNV-1a hash of a card's front and back, used as its progress key.
pub fn card_key(front: &str, back: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in front
        .trim()
        .bytes()
        .chain(core::iter::once(0x1f))
        .chain(back.trim().bytes())
    {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Picks the study day. A live clock gives the Unix day. Without one, each
/// topic opened counts as the next day, and a stale clock never moves the
/// day backwards.
pub fn study_day(live_unix: Option<u64>, stale_unix: Option<u64>, stored_day: u32) -> u32 {
    if let Some(unix) = live_unix {
        return ((unix / 86_400) as u32).max(stored_day);
    }
    let stale = stale_unix.map(|u| (u / 86_400) as u32).unwrap_or(0);
    stored_day.saturating_add(1).max(stale)
}

/// Card indexes to study on `today`: due reviews first (earliest due first),
/// then new cards in file order up to the daily limit.
pub fn build_queue(keys: &[u32], progress: &Progress, today: u32) -> Vec<u16> {
    let mut due: Vec<(u32, u16)> = Vec::new();
    let mut fresh: Vec<u16> = Vec::new();
    let new_left = progress.new_left(today) as usize;
    for (index, key) in keys.iter().enumerate().take(FLASHCARDS_MAX_QUEUE) {
        match progress.get(*key) {
            Some(state) if state.reps > 0 || state.lapses > 0 => {
                if state.due <= today {
                    due.push((state.due, index as u16));
                }
            }
            Some(state) if state.due <= today => due.push((state.due, index as u16)),
            Some(_) => {}
            None => {
                if fresh.len() < new_left {
                    fresh.push(index as u16);
                }
            }
        }
    }
    due.sort_by_key(|(day, index)| (*day, *index));
    let mut queue: Vec<u16> = due.into_iter().map(|(_, index)| index).collect();
    queue.extend(fresh);
    queue
}

/// Counts for the topic summary: (due today, new available, learned).
pub fn topic_counts(keys: &[u32], progress: &Progress, today: u32) -> (usize, usize, usize) {
    let mut due = 0;
    let mut fresh = 0;
    let mut learned = 0;
    for key in keys {
        match progress.get(*key) {
            Some(state) => {
                if state.due <= today {
                    due += 1;
                } else {
                    learned += 1;
                }
            }
            None => fresh += 1,
        }
    }
    (due, fresh.min(progress.new_left(today) as usize), learned)
}

/// Earliest due day after `today`, if any card is scheduled.
pub fn next_due_after(keys: &[u32], progress: &Progress, today: u32) -> Option<u32> {
    keys.iter()
        .filter_map(|key| progress.get(*key))
        .map(|state| state.due)
        .filter(|due| *due > today)
        .min()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sm2_intervals_follow_the_standard_schedule() {
        let mut state = CardState::new(1);
        state = state.review(Grade::Good, 100);
        assert_eq!((state.reps, state.interval, state.due), (1, 1, 101));
        state = state.review(Grade::Good, 101);
        assert_eq!((state.reps, state.interval, state.due), (2, 6, 107));
        state = state.review(Grade::Good, 107);
        assert_eq!(state.interval, 15); // 6 * 2.5
        assert_eq!(state.ease, 250);
        state = state.review(Grade::Easy, 122);
        assert_eq!(state.ease, 260);
        assert_eq!(state.interval, 39); // 15 * 2.6
    }

    #[test]
    fn again_resets_and_lowers_ease() {
        let mut state = CardState::new(1);
        state = state.review(Grade::Good, 10);
        state = state.review(Grade::Good, 11);
        state = state.review(Grade::Again, 17);
        assert_eq!(
            (state.reps, state.interval, state.due, state.lapses),
            (0, 0, 17, 1)
        );
        assert_eq!(state.ease, 196);
        let hard = CardState::new(2).review(Grade::Hard, 5);
        assert_eq!(hard.ease, 236);
        let mut low = CardState::new(3);
        for _ in 0..10 {
            low = low.review(Grade::Again, 1);
        }
        assert_eq!(low.ease, 130);
    }

    #[test]
    fn progress_round_trips_and_ignores_junk() {
        let mut progress = Progress::default();
        progress.day = 9;
        progress.grade(0xdead_beef, Grade::Good, 9);
        progress.grade(0x0000_0001, Grade::Again, 9);
        let text = progress.serialize();
        let parsed = Progress::parse(&text);
        assert_eq!(parsed, progress);
        let junk = Progress::parse("V1 day=x newday=3\nzz 1 2 3\n0000000a 1 1 250 4\n");
        assert_eq!(junk.new_day, 3);
        assert_eq!(junk.cards.len(), 1);
        assert_eq!(junk.cards[0].lapses, 0);
    }

    #[test]
    fn queue_puts_due_reviews_first_and_limits_new_cards() {
        let keys: Vec<u32> = (0..40).collect();
        let mut progress = Progress::default();
        progress.cards.push(CardState {
            key: 5,
            reps: 2,
            interval: 6,
            ease: 250,
            due: 50,
            lapses: 0,
        });
        progress.cards.push(CardState {
            key: 7,
            reps: 1,
            interval: 1,
            ease: 250,
            due: 48,
            lapses: 0,
        });
        progress.cards.push(CardState {
            key: 9,
            reps: 1,
            interval: 1,
            ease: 250,
            due: 60,
            lapses: 0,
        });
        let queue = build_queue(&keys, &progress, 50);
        assert_eq!(&queue[..2], &[7, 5]);
        assert_eq!(queue.len(), 2 + FLASHCARDS_NEW_PER_DAY as usize);
        assert!(!queue.contains(&9));
        progress.new_day = 50;
        progress.new_seen = 18;
        assert_eq!(build_queue(&keys, &progress, 50).len(), 4);
        assert_eq!(next_due_after(&keys, &progress, 50), Some(60));
        assert_eq!(topic_counts(&keys, &progress, 50), (2, 2, 1));
    }

    #[test]
    fn new_card_count_resets_each_day() {
        let mut progress = Progress::default();
        for key in 0..3 {
            progress.grade(key, Grade::Good, 4);
        }
        assert_eq!(progress.new_left(4), FLASHCARDS_NEW_PER_DAY - 3);
        assert_eq!(progress.new_left(5), FLASHCARDS_NEW_PER_DAY);
        progress.grade(0, Grade::Good, 5);
        assert_eq!(progress.new_left(5), FLASHCARDS_NEW_PER_DAY);
    }

    #[test]
    fn study_day_uses_clock_or_session_counter() {
        assert_eq!(study_day(Some(86_400 * 20_000 + 5), None, 3), 20_000);
        assert_eq!(study_day(Some(86_400 * 10), None, 20), 20);
        assert_eq!(study_day(None, None, 0), 1);
        assert_eq!(study_day(None, Some(86_400 * 30), 7), 30);
        assert_eq!(study_day(None, Some(86_400 * 30), 31), 32);
    }

    #[test]
    fn card_key_ignores_surrounding_space() {
        assert_eq!(card_key(" Hola ", "Hello"), card_key("Hola", "Hello "));
        assert_ne!(card_key("Hola", "Hello"), card_key("Hello", "Hola"));
        assert_ne!(card_key("ab", "c"), card_key("a", "bc"));
    }

    #[test]
    fn retain_drops_removed_cards() {
        let mut progress = Progress::default();
        progress.grade(1, Grade::Good, 1);
        progress.grade(2, Grade::Good, 1);
        progress.retain_keys(&[2, 3]);
        assert_eq!(progress.cards.len(), 1);
        assert_eq!(progress.cards[0].key, 2);
    }
}
