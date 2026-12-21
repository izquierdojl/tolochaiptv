//! Cancellable search worker (T084; research.md R-08): one dedicated thread runs the latest
//! query; a new keystroke cancels the query in progress and drops queued ones, so typing never
//! waits for an old search.

use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use tolocha_core::ports::CancelToken;
use tolocha_core::search::{Scope, SearchIndex};

type Deliver = Box<dyn FnOnce(u64, Vec<u32>) + Send>;

struct Job {
    index: Arc<SearchIndex>,
    query: String,
    scope: Scope,
    hidden: Vec<bool>,
    generation: u64,
    cancel: CancelToken,
    deliver: Deliver,
}

pub struct SearchWorker {
    tx: Sender<Job>,
    current: Mutex<Option<CancelToken>>,
}

impl std::fmt::Debug for SearchWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchWorker").finish_non_exhaustive()
    }
}

/// A query to run.
#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub query: String,
    pub scope: Scope,
    /// `hidden[g]` excludes group `g` (FR-027).
    pub hidden: Vec<bool>,
    pub generation: u64,
}

impl SearchWorker {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = thread::Builder::new()
            .name("search".into())
            .spawn(move || work(&rx));
        if let Err(err) = spawned {
            log::error!("could not start the search thread: {err}");
        }
        Self {
            tx,
            current: Mutex::new(None),
        }
    }

    /// Runs `request` on `index`, cancelling the previous query. `deliver` receives the
    /// generation and the results unless the query is cancelled first.
    pub fn submit(
        &self,
        index: Arc<SearchIndex>,
        request: SearchRequest,
        deliver: impl FnOnce(u64, Vec<u32>) + Send + 'static,
    ) {
        let cancel = CancelToken::new();
        if let Some(previous) = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(cancel.clone())
        {
            previous.cancel();
        }
        let job = Job {
            index,
            query: request.query,
            scope: request.scope,
            hidden: request.hidden,
            generation: request.generation,
            cancel,
            deliver: Box::new(deliver),
        };
        if self.tx.send(job).is_err() {
            log::error!("search thread is gone");
        }
    }

    /// Cancels the query in progress, if any (the search view closed).
    pub fn cancel(&self) {
        if let Some(current) = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            current.cancel();
        }
    }
}

fn work(rx: &Receiver<Job>) {
    while let Ok(mut job) = rx.recv() {
        // Only the newest queued query matters.
        while let Ok(newer) = rx.try_recv() {
            job = newer;
        }
        if job.cancel.is_cancelled() {
            continue;
        }
        let results = job
            .index
            .query(&job.query, job.scope, &job.hidden, &job.cancel);
        if let Some(results) = results
            && !job.cancel.is_cancelled()
        {
            (job.deliver)(job.generation, results);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    fn index() -> Arc<SearchIndex> {
        let mut list = String::from("#EXTM3U\n");
        for i in 0..20_000 {
            list.push_str(&format!("#EXTINF:-1,Canal {i} Telemadrid\nhttp://e/{i}\n"));
        }
        let snapshot = Arc::new(tolocha_core::m3u::parse(list.as_bytes()).unwrap());
        Arc::new(SearchIndex::build(snapshot))
    }

    fn request(query: &str, generation: u64) -> SearchRequest {
        SearchRequest {
            query: query.into(),
            scope: Scope::All,
            hidden: vec![false; 1],
            generation,
        }
    }

    #[test]
    fn delivers_results() {
        let worker = SearchWorker::new();
        let (tx, rx) = mpsc::channel();
        worker.submit(index(), request("telemadrid", 1), move |g, r| {
            tx.send((g, r)).unwrap();
        });
        let (generation, results) = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(generation, 1);
        assert_eq!(results.len(), 20_000);
    }

    #[test]
    fn a_new_query_supersedes_the_previous_ones() {
        let worker = SearchWorker::new();
        let index = index();
        let (tx, rx) = mpsc::channel();
        for generation in 1..=20 {
            let tx = tx.clone();
            worker.submit(
                Arc::clone(&index),
                request("telemafrid", generation),
                move |g, _| tx.send(g).unwrap(),
            );
        }
        drop(tx);
        let delivered: Vec<u64> = rx.iter().collect();
        assert_eq!(delivered.last(), Some(&20), "{delivered:?}");
        assert!(
            delivered.len() < 20,
            "older queries were dropped: {delivered:?}"
        );
    }

    #[test]
    fn cancel_drops_the_pending_query() {
        let worker = SearchWorker::new();
        let (tx, rx) = mpsc::channel::<u64>();
        // Keep the thread busy so the second query is still queued when cancelled.
        worker.submit(index(), request("telemafrid", 1), |_, _| {});
        worker.submit(index(), request("canal", 2), move |g, _| {
            tx.send(g).unwrap()
        });
        worker.cancel();
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_err());
    }
}
