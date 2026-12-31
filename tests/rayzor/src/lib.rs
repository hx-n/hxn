//! The fixture for the Rayzor binding: every type it passes, and an object
//! borrowed, given away, returned and closed. It counts its live objects, so
//! the program can tell that each was released.

use std::sync::atomic::{AtomicI32, Ordering};

static LIVE: AtomicI32 = AtomicI32::new(0);

/// A number that counts as live until it is released.
#[hxn::interface]
pub struct Token {
    id: i32,
}

impl Drop for Token {
    fn drop(&mut self) {
        LIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

fn token(id: i32) -> Token {
    LIVE.fetch_add(1, Ordering::Relaxed);
    Token { id }
}

#[hxn::methods]
impl Token {
    /// Fails for a negative number.
    pub fn new(id: i32) -> Result<Self, String> {
        if id < 0 {
            Err(format!("bad id {id}"))
        } else {
            Ok(token(id))
        }
    }

    pub fn id(&self) -> i32 {
        self.id
    }

    pub fn twin(&self) -> Token {
        token(self.id)
    }

    /// None for an odd number.
    pub fn half(&self) -> Option<Token> {
        (self.id % 2 == 0).then(|| token(self.id / 2))
    }

    pub fn add(&mut self, other: &Token, extra: Option<&Token>) -> i32 {
        self.id += other.id + extra.map_or(0, |extra| extra.id);
        self.id
    }

    pub fn swap(&mut self, other: &mut Token) {
        std::mem::swap(&mut self.id, &mut other.id);
    }

    pub fn eat(&mut self, other: Token) {
        self.id += other.id;
    }

    /// Whether there was one to eat. Adds 100 otherwise.
    pub fn eat_maybe(&mut self, other: Option<Token>) -> bool {
        let given = other.is_some();
        self.id += other.map_or(100, |other| other.id);
        given
    }

    pub fn finish(self) -> i32 {
        self.id * 10
    }

    /// How many have not been released.
    pub fn live() -> i32 {
        LIVE.load(Ordering::Relaxed)
    }
}

#[hxn::function]
pub fn flip(on: bool) -> bool {
    !on
}

#[hxn::function]
pub fn negate(value: i32) -> i32 {
    value.wrapping_neg()
}

#[hxn::function]
pub fn before(value: i64) -> i64 {
    value - 1
}

#[hxn::function]
pub fn scale(value: f64, by: f32) -> f32 {
    value as f32 * by
}

#[hxn::function]
pub fn small(value: u8) -> u8 {
    value / 2
}

#[hxn::function]
pub fn unsigned(value: u32) -> u32 {
    value
}

// Its parameter has the name of one of the adapter's helpers.
#[hxn::function]
pub fn echo(text: &str) -> String {
    text.to_owned()
}

#[hxn::function]
pub fn boom() -> i32 {
    panic!("a bug in the library")
}
