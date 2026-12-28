use serde::Serialize;
use ts_rs::TS;

use crate::domain::ModelPrice;
use crate::providers::profiles::{self, Rates};

const SEARCH: f64 = 0.01;
const LONG_WRITE: f64 = 2.0;
const FAST: f64 = 2.0;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cache_write_long: u64,
}

impl Tokens {
    pub fn all(&self) -> u64 {
        self.input + self.output + self.cache_read + self.writes()
    }

    pub fn writes(&self) -> u64 {
        self.cache_write + self.cache_write_long
    }

    pub fn prompt(&self) -> u64 {
        self.input + self.cache_read + self.writes()
    }

    pub fn add(&mut self, o: &Tokens) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.cache_write_long += o.cache_write_long;
    }
}

const VENDORS: [&str; 3] = ["anthropic", "openai", "google"];

pub fn rates(model: &str) -> Option<&'static Rates> {
    VENDORS
        .iter()
        .find_map(|v| profiles::exact(v, model))
        .and_then(profiles::Profile::rates)
}

pub fn name(model: &str) -> Option<String> {
    VENDORS
        .iter()
        .find_map(|v| profiles::exact(v, model))
        .map(|p| p.name.clone())
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Costs {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
    pub cache_write: f64,
    pub search: f64,
}

impl Costs {
    pub fn all(&self) -> f64 {
        self.input + self.output + self.cache_read + self.cache_write + self.search
    }

    pub fn add(&mut self, o: &Costs) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.search += o.search;
    }
}

pub fn cost(rates: &Rates, t: &Tokens, searches: u32, fast: bool) -> Costs {
    let c = plain(rates.at(t.prompt()), t);
    let by = if fast { FAST } else { 1.0 };
    Costs {
        input: c.input * by,
        output: c.output * by,
        cache_read: c.cache_read * by,
        cache_write: c.cache_write * by,
        search: f64::from(searches) * SEARCH,
    }
}

pub fn long_write(r: &ModelPrice) -> f64 {
    r.cache_write.map_or(r.input, |_| r.input * LONG_WRITE)
}

pub fn plain(r: &ModelPrice, t: &Tokens) -> Costs {
    let of = |n: u64, price: f64| n as f64 * price / 1_000_000.0;
    Costs {
        input: of(t.input, r.input),
        output: of(t.output, r.output),
        cache_read: of(t.cache_read, r.cache_read.unwrap_or(r.input)),
        cache_write: of(t.cache_write, r.cache_write.unwrap_or(r.input))
            + of(t.cache_write_long, long_write(r)),
        search: 0.0,
    }
}
