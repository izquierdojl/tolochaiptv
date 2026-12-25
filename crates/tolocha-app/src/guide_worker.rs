//! The thread that reads the stored guide for the screens (specification 005): no disk on the
//! interface thread, and answers in the order they were asked for.

use std::sync::Arc;
use std::sync::mpsc;
use std::thread;

use tolocha_core::guide::Programme;
use tolocha_core::guide::schedule::Slot;
use tolocha_core::model::PlaylistId;
use tolocha_core::ports::GuideStore;
use tolocha_ui::controllers::grid::Wanted;
use tolocha_ui::guide_view::GuideData;

/// Who asked for the data of a programme; channels are those of the playlist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The grid, and the channel to watch if the programme is on now.
    Grid { watch: Option<u32> },
    /// The programmes of a channel.
    Schedule,
    /// The video of this channel.
    Player(u32),
}

/// What the screens ask of the stored guide.
#[derive(Debug, Clone)]
pub enum Request {
    /// Now and next of every channel.
    Now { id: PlaylistId, at: i64 },
    /// The programmes of one channel.
    Day {
        id: PlaylistId,
        channel: u32,
        from: i64,
        to: i64,
    },
    Programme {
        id: PlaylistId,
        channel: u32,
        start: i64,
        place: Place,
    },
    /// The rows the grid needs.
    Grid { id: PlaylistId, wanted: Wanted },
}

#[derive(Debug)]
pub enum Reply {
    Now {
        id: PlaylistId,
        data: Option<GuideData>,
        at: i64,
    },
    Day(Vec<Programme>),
    Programme {
        programme: Option<Programme>,
        place: Place,
    },
    Grid {
        wanted: Wanted,
        programmes: Vec<(u32, Vec<Slot>)>,
    },
}

#[derive(Debug, Clone)]
pub struct GuideReader {
    requests: mpsc::Sender<Request>,
}

/// Now and next of every channel; `None` without a guide.
fn read_now(store: &dyn GuideStore, id: PlaylistId, at: i64) -> Option<GuideData> {
    let data = store.links(id).and_then(|links| {
        if links.is_empty() {
            return Ok(None);
        }
        let channels = store.now_next(id, at)?;
        Ok(Some(GuideData::new(links, channels)))
    });
    data.unwrap_or_else(|err| {
        log::warn!("could not read the guide: {err}");
        None
    })
}

fn answer(store: &dyn GuideStore, request: Request) -> Reply {
    let failed = |err| log::warn!("could not read the guide: {err}");
    match request {
        Request::Now { id, at } => Reply::Now {
            id,
            data: read_now(store, id, at),
            at,
        },
        Request::Day {
            id,
            channel,
            from,
            to,
        } => Reply::Day(
            store
                .day(id, channel, from, to)
                .map_err(failed)
                .unwrap_or_default(),
        ),
        Request::Programme {
            id,
            channel,
            start,
            place,
        } => Reply::Programme {
            place,
            programme: store
                .programme(id, channel, start)
                .map_err(failed)
                .ok()
                .flatten(),
        },
        Request::Grid { id, wanted } => {
            let programmes = store
                .grid(id, &wanted.numbers, wanted.from, wanted.to)
                .map_err(failed)
                .unwrap_or_default();
            Reply::Grid { wanted, programmes }
        }
    }
}

impl GuideReader {
    pub fn new(store: Arc<dyn GuideStore>, reply: impl Fn(Reply) + Send + 'static) -> Self {
        let (requests, received) = mpsc::channel::<Request>();
        let spawned = thread::Builder::new()
            .name("tolocha-guide".into())
            .spawn(move || {
                while let Ok(request) = received.recv() {
                    reply(answer(&*store, request));
                }
            });
        if let Err(err) = spawned {
            log::error!("could not start the guide thread: {err}");
        }
        Self { requests }
    }

    pub fn ask(&self, request: Request) {
        if self.requests.send(request).is_err() {
            log::warn!("the guide thread is gone");
        }
    }
}
