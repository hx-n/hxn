//! The fixture for the Rayzor binding: every type it passes, plain data, and
//! an object borrowed, given away, returned and closed. It counts its live objects, so
//! the program can tell that each was released.

use std::sync::atomic::{AtomicI32, Ordering};

use hxn::AtomicFlag;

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

/// A token with a `close` of its own, which the object outlives.
#[hxn::interface]
pub struct Door {
    token: Token,
    open: bool,
}

#[hxn::methods]
impl Door {
    pub fn new(id: i32) -> Self {
        Self {
            token: token(id),
            open: true,
        }
    }

    pub fn close(&mut self) -> i32 {
        self.open = false;
        self.token.id
    }

    pub fn is_open(&self) -> bool {
        self.open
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

#[hxn::function]
pub fn reversed(from: &[u8]) -> Vec<u8> {
    from.iter().rev().copied().collect()
}

/// Adds `from` to `into`, as far as the shorter one goes.
#[hxn::function]
pub fn add_into(into: &mut [u8], from: &[u8]) {
    for (into, from) in into.iter_mut().zip(from) {
        *into = into.wrapping_add(*from);
    }
}

#[hxn::function]
pub fn total(of: &[f32]) -> f64 {
    of.iter().fold(0.0, |sum, value| sum + f64::from(*value))
}

/// Doubles each element.
#[hxn::function]
pub fn twice(into: &mut [f64]) {
    into.iter_mut().for_each(|value| *value *= 2.0);
}

/// Writes the elements of `from`, as far as the shorter one goes.
#[hxn::function]
pub fn widen(from: &[i16], into: &mut [i32]) {
    for (into, from) in into.iter_mut().zip(from) {
        *into = i32::from(*from);
    }
}

#[hxn::function]
pub fn ones(of: &[u32]) -> u32 {
    of.iter().map(|value| value.count_ones()).sum()
}

/// Fills `into` with a count down to `to`.
#[hxn::function]
pub fn countdown(into: &mut [u16], to: u16) {
    let mut value = to;
    for into in into.iter_mut().rev() {
        *into = value;
        value = value.wrapping_add(1);
    }
}

/// Counts `progress` up by `steps`, and sets `done`.
#[hxn::function]
pub fn work(steps: i32, progress: &AtomicI32, done: &AtomicFlag) -> bool {
    for _ in 0..steps {
        progress.fetch_add(1, Ordering::Relaxed);
    }
    done.swap(true)
}

#[hxn::data]
#[derive(Clone, Copy, PartialEq)]
pub enum Unit {
    Each,
    Kilo,
}

#[hxn::data]
#[derive(Clone)]
pub struct Item {
    pub name: String,
    pub amount: f64,
    pub count: i64,
    pub unit: Unit,
    pub tags: Vec<String>,
    pub note: Option<String>,
    pub limit: Option<i32>,
}

/// Why an item is refused.
#[hxn::data]
#[derive(Clone, Debug)]
pub enum Refusal {
    Unnamed,
    Over { limit: i32, name: String },
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unnamed => write!(f, "no name"),
            Self::Over { limit, name } => write!(f, "{name} is over {limit}"),
        }
    }
}

/// The item with twice the amount, and one more tag.
#[hxn::function]
pub fn doubled(item: &Item) -> Result<Item, Refusal> {
    if item.name.is_empty() {
        return Err(Refusal::Unnamed);
    }
    let mut made = item.clone();
    made.amount *= 2.0;
    made.count *= 2;
    made.tags.push(String::from("doubled"));
    match item.limit {
        Some(limit) if made.amount > f64::from(limit) => Err(Refusal::Over {
            limit,
            name: made.name,
        }),
        _ => Ok(made),
    }
}

#[hxn::function]
pub fn other_unit(unit: Unit) -> Unit {
    match unit {
        Unit::Each => Unit::Kilo,
        Unit::Kilo => Unit::Each,
    }
}

#[hxn::function]
pub fn longest(words: &[String]) -> Option<String> {
    words.iter().max_by_key(|word| word.len()).cloned()
}
