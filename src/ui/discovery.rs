//! Shared source fan-out for the command palette and registration. A slow
//! list must not block selecting an already identified local instrument.

use super::RunTask;
use crate::{
    app::App,
    market::{self, Candidate, ProviderId, Search},
    model::Model,
};
use futures_util::{StreamExt as _, stream::FuturesUnordered};
use std::collections::HashSet;

pub fn local(model: &Model, query: &str, registered: bool) -> Vec<Candidate> {
    let mut seen = HashSet::new();
    let query = query.trim().to_lowercase();
    model
        .settings
        .watchlist
        .iter()
        .chain(model.manual.entries.iter().filter(|_| registered).map(|e| &e.input.instrument))
        .filter(|i| {
            query.is_empty()
                || [&i.base, &i.symbol, &i.pair_label()]
                    .into_iter()
                    .chain(i.name.as_ref())
                    .any(|s| s.to_lowercase().contains(&query))
        })
        .filter(|i| seen.insert(i.id()))
        .map(|i| Candidate { instrument: i.clone(), liquidity: None, manual: false })
        .collect()
}

pub struct Sources {
    replies: FuturesUnordered<RunTask<Search>>,
    fallback: Vec<Candidate>,
}

impl Sources {
    pub fn query(app: &App, exchange: ProviderId, query: String) -> Self {
        let replies = market::search_sources(exchange)
            .map(|source| {
                let query = query.clone();
                super::run(app, async move { source.provider().search(&query).await })
            })
            .collect();
        Self { replies, fallback: Vec::new() }
    }
    pub async fn next(&mut self) -> Option<(Search, bool)> {
        let mut reply = self.replies.next().await?.unwrap_or_else(|_| Search {
            notes: vec![t!("finder.failure").into()],
            ..Default::default()
        });
        // A guessed ticker from a failed instrument directory must never
        // outrank a real result simply because its request failed faster.
        let (identified, manual) =
            reply.candidates.into_iter().partition::<Vec<_>, _>(|c| !c.manual);
        self.fallback.extend(manual);
        reply.candidates = identified;
        let final_reply = self.replies.is_empty();
        if final_reply {
            reply.candidates.append(&mut self.fallback);
        }
        Some((reply, final_reply))
    }
}
