//! Host tests for the Flashcards app model: CARDS.TXT and Anki CARDS.TSV
//! parsing, and SM-2 spaced repetition.

#![allow(dead_code)]

extern crate alloc;

mod lua {
    pub mod flashcards_script {
        include!("../src/vaachak_x4/lua/flashcards_script.rs");
    }
    pub mod flashcards_srs {
        include!("../src/vaachak_x4/lua/flashcards_srs.rs");
    }
}
