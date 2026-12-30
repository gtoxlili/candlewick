//! Public specifications, cached only while this account is being watched.
//! A new listing retries after a short delay. No background refresh task.
use crate::portfolio::Payoff;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Debug)]
pub struct Contract {
    pub payoff: Payoff,
    pub settle: String,
}

pub type Contracts = HashMap<String, Contract>;

struct Sheet {
    fetched: Instant,
    values: Contracts,
}

#[derive(Default)]
pub struct Catalog(HashMap<&'static str, Sheet>);

impl Catalog {
    /// Do not request a product family unless the user has an open
    /// position in that family. Suppress repeated failures for 60 s.
    pub fn needs<'a>(&self, family: &str, mut symbols: impl Iterator<Item = &'a str>) -> bool {
        let Some(first) = symbols.next() else { return false };
        let Some(sheet) = self.0.get(family) else { return true };
        let age = sheet.fetched.elapsed();
        age >= Duration::from_secs(3600)
            || (age >= Duration::from_secs(60)
                && std::iter::once(first).chain(symbols).any(|id| !sheet.values.contains_key(id)))
    }
    pub fn set(&mut self, family: &'static str, values: Contracts) {
        self.0.insert(family, Sheet { fetched: Instant::now(), values });
    }
    pub fn get(&self, family: &str, symbol: &str) -> Option<&Contract> {
        self.0.get(family)?.values.get(symbol)
    }
}
