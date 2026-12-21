//! Downloads the logos the lists ask for: 4 at a time, the latest request first (the rows on
//! screen), no retries (FR-013; research.md R-05). Logo URLs are never logged.

use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;

use tolocha_core::ports::{CancelToken, FetchRequest, Fetcher, LogoCache, LogoLookup};
use tolocha_core::redact::SecretUrl;

const THREADS: usize = 4;
/// Requests waiting; older ones are dropped (their rows have scrolled away long ago).
const QUEUE: usize = 64;

/// User agent and referrer of the shown playlist (FR-022b).
#[derive(Debug, Clone, Default)]
pub struct LogoHeaders {
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
}

type Done = Box<dyn Fn(String, Option<PathBuf>) + Send + Sync>;

struct Queue {
    urls: Vec<String>,
    headers: LogoHeaders,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
    cache: Arc<dyn LogoCache>,
    fetcher: Arc<dyn Fetcher>,
    max_bytes: usize,
    done: Done,
}

#[derive(Clone)]
pub struct LogoLoader {
    shared: Arc<Shared>,
}

impl LogoLoader {
    /// `done` runs on a download thread with the file of each served URL, or `None`.
    pub fn start(
        cache: Arc<dyn LogoCache>,
        fetcher: Arc<dyn Fetcher>,
        max_bytes: usize,
        done: impl Fn(String, Option<PathBuf>) + Send + Sync + 'static,
    ) -> Self {
        let shared = Arc::new(Shared {
            queue: Mutex::new(Queue {
                urls: Vec::new(),
                headers: LogoHeaders::default(),
            }),
            wake: Condvar::new(),
            cache,
            fetcher,
            max_bytes,
            done: Box::new(done),
        });
        for i in 0..THREADS {
            let shared = Arc::clone(&shared);
            let spawned = thread::Builder::new()
                .name(format!("logos-{i}"))
                .spawn(move || work(&shared));
            if let Err(err) = spawned {
                log::error!("could not start logo thread: {err}");
            }
        }
        Self { shared }
    }

    pub fn set_headers(&self, headers: LogoHeaders) {
        lock(&self.shared.queue).headers = headers;
    }

    /// Queues `url`. Returns the request dropped to make room, if any.
    pub fn request(&self, url: &str) -> Option<String> {
        let dropped = {
            let mut queue = lock(&self.shared.queue);
            queue.urls.push(url.to_owned());
            (queue.urls.len() > QUEUE).then(|| queue.urls.remove(0))
        };
        self.shared.wake.notify_one();
        dropped
    }
}

fn lock(queue: &Mutex<Queue>) -> std::sync::MutexGuard<'_, Queue> {
    queue.lock().unwrap_or_else(PoisonError::into_inner)
}

fn work(shared: &Shared) {
    loop {
        let (url, headers) = {
            let mut queue = lock(&shared.queue);
            loop {
                if let Some(url) = queue.urls.pop() {
                    break (url, queue.headers.clone());
                }
                queue = shared
                    .wake
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let file = load(shared, &url, headers);
        (shared.done)(url, file);
    }
}

fn load(shared: &Shared, url: &str, headers: LogoHeaders) -> Option<PathBuf> {
    match shared.cache.get(url) {
        LogoLookup::Hit(path) => Some(path),
        LogoLookup::RecentlyFailed => None,
        LogoLookup::Miss => {
            let request = FetchRequest {
                url: SecretUrl::new(url),
                user_agent: headers.user_agent,
                referrer: headers.referrer,
            };
            let mut bytes = Vec::new();
            let read = shared
                .fetcher
                .open(&request, &CancelToken::new())
                .ok()
                .and_then(|body| {
                    // One byte over the limit is enough for the cache to reject it.
                    let limit = shared.max_bytes as u64 + 1;
                    body.take(limit).read_to_end(&mut bytes).ok()
                });
            if read.is_some() {
                shared.cache.store(url, &bytes).ok()
            } else {
                shared.cache.mark_failed(url);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::sync::mpsc;
    use std::time::Duration;

    use tolocha_core::testing::{FakeFetcher, FakeResponse, MemLogoCache};

    use super::*;

    #[test]
    fn downloads_once_and_remembers_failures() {
        let fetcher = Arc::new(FakeFetcher::default());
        fetcher.respond("http://x.example/a.png", FakeResponse::body("picture"));
        let cache = Arc::new(MemLogoCache::default());
        let (tx, rx) = mpsc::channel();
        let loader = LogoLoader::start(cache, fetcher.clone(), 1024, move |url, file| {
            let _ = tx.send((url, file));
        });
        let ask = |url: &str| {
            loader.request(url);
            rx.recv_timeout(Duration::from_secs(5)).unwrap().1
        };

        let first = ask("http://x.example/a.png");
        assert!(first.is_some());
        assert_eq!(ask("http://x.example/a.png"), first);
        assert_eq!(ask("http://x.example/missing.png"), None);
        assert_eq!(ask("http://x.example/missing.png"), None);
        assert_eq!(fetcher.requests().len(), 2);
    }
}
