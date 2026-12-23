//! Specification 004, user story 2: what is kept of a film or an episode (data-model.md
//! "Progreso").
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::{Duration, Instant};

use tolocha_core::identity::ChannelKey;
use tolocha_core::progress::{
    Progress, ProgressState, ProgressTracker, ProgressUpdate, Resume, resume_point, start_point,
};
use tolocha_core::video::Media;

const DURATION: i64 = 1_000_000;

fn key() -> ChannelKey {
    "name:film".parse().unwrap()
}

fn saved(position_ms: i64, state: ProgressState) -> Progress {
    Progress {
        key: key(),
        position_ms,
        duration_ms: Some(DURATION),
        state,
    }
}

fn partial(position_ms: i64) -> ProgressUpdate {
    ProgressUpdate::Save(saved(position_ms, ProgressState::Partial))
}

fn watched() -> ProgressUpdate {
    ProgressUpdate::Save(saved(0, ProgressState::Watched))
}

fn video(duration_ms: i64) -> Media {
    Media::Video {
        duration_ms,
        seekable: true,
    }
}

struct Player {
    tracker: ProgressTracker,
    now: Instant,
    position: i64,
}

impl Player {
    fn at(position: i64) -> Self {
        let mut player = Self {
            tracker: ProgressTracker::new(key(), DURATION),
            now: Instant::now(),
            position,
        };
        assert!(player.sample().is_none());
        player
    }

    fn sample(&mut self) -> Option<ProgressUpdate> {
        self.tracker.observe(self.position, self.now)
    }

    /// Plays for `seconds`, two samples a second, and returns what was asked to be saved.
    fn play(&mut self, seconds: u32) -> Vec<ProgressUpdate> {
        (0..seconds * 2)
            .filter_map(|_| {
                self.now += Duration::from_millis(500);
                self.position += 500;
                self.sample()
            })
            .collect()
    }

    fn jump(&mut self, to: i64) {
        self.position = to;
        assert!(self.sample().is_none(), "a jump is not playing");
    }

    fn leave(&mut self) -> Option<ProgressUpdate> {
        self.tracker.save(self.position)
    }
}

#[test]
fn nothing_is_kept_before_thirty_seconds_of_playing() {
    let mut p = Player::at(100_000);
    assert!(p.play(29).is_empty());
    assert_eq!(p.leave(), None);
    p.jump(500_000);
    assert_eq!(p.leave(), None, "jumps do not count");
    // Paused: the position does not move, however long it takes.
    p.now += Duration::from_secs(600);
    assert_eq!(p.sample(), None);
    assert_eq!(p.play(1), [partial(501_000)]);
}

#[test]
fn it_is_saved_every_ten_seconds_and_when_asked() {
    let mut p = Player::at(0);
    let updates = p.play(60);
    assert_eq!(
        updates,
        [
            partial(30_000),
            partial(40_000),
            partial(50_000),
            partial(60_000)
        ]
    );
    p.play(3);
    assert_eq!(p.leave(), Some(partial(63_000)));
}

#[test]
fn past_95_percent_of_playing_it_is_watched() {
    let mut p = Player::at(900_000);
    p.play(40);
    p.jump(960_000);
    assert_eq!(p.leave(), Some(partial(960_000)), "a jump is not enough");
    let updates = p.play(1);
    assert_eq!(updates, [watched()], "once");
    assert!(p.play(20).is_empty());
    assert_eq!(p.leave(), None);
    // Watched again from earlier for thirty seconds: halfway once more.
    p.jump(100_000);
    assert!(p.play(29).is_empty());
    assert_eq!(p.play(1), [partial(130_000)]);
}

#[test]
fn reaching_the_end_marks_it() {
    let mut p = Player::at(900_000);
    p.play(31);
    assert_eq!(p.tracker.ended(), Some(watched()));

    let mut skipped = Player::at(0);
    skipped.jump(999_000);
    assert_eq!(skipped.tracker.ended(), None, "nothing was played");

    let mut short = ProgressTracker::new(key(), 20_000);
    assert_eq!(
        short.ended(),
        Some(ProgressUpdate::Save(Progress {
            duration_ms: Some(20_000),
            ..saved(0, ProgressState::Watched)
        }))
    );
}

#[test]
fn after_marking_or_clearing_nothing_more_is_saved() {
    let mut p = Player::at(0);
    p.play(40);
    p.tracker.stop();
    assert!(p.play(60).is_empty());
    assert_eq!(p.leave(), None);
    assert_eq!(p.tracker.ended(), None);
}

#[test]
fn without_jumps_the_old_position_is_kept_until_passed() {
    let mut p = Player::at(0);
    p.tracker.keep_until(100_000);
    assert!(p.play(90).is_empty());
    assert_eq!(p.leave(), None);
    assert_eq!(p.play(15)[0], partial(100_000));
}

#[test]
fn where_to_start() {
    let half = saved(400_000, ProgressState::Partial);
    let seen = saved(0, ProgressState::Watched);
    assert_eq!(start_point(Some(&half)), Some(400_000));
    assert_eq!(start_point(Some(&seen)), None);
    assert_eq!(start_point(None), None);

    assert_eq!(
        resume_point(Some(&half), video(DURATION)),
        Resume::At(400_000)
    );
    assert_eq!(
        resume_point(Some(&half), video(DURATION + 20_000)),
        Resume::At(400_000)
    );
    assert_eq!(
        resume_point(Some(&half), video(DURATION + 20_001)),
        Resume::Stale
    );
    assert_eq!(
        resume_point(Some(&half), video(DURATION - 20_001)),
        Resume::Stale
    );
    assert_eq!(resume_point(Some(&half), Media::Live), Resume::Stale);
    assert_eq!(
        resume_point(Some(&seen), video(DURATION)),
        Resume::FromStart
    );
    assert_eq!(resume_point(None, Media::Live), Resume::FromStart);
    // Marked without opening: the duration is not known yet.
    let marked = Progress {
        duration_ms: None,
        ..seen
    };
    assert_eq!(
        resume_point(Some(&marked), video(DURATION)),
        Resume::FromStart
    );
}

#[test]
fn the_percentage_is_never_none_nor_all() {
    assert_eq!(saved(0, ProgressState::Partial).percent(), Some(1));
    assert_eq!(saved(429_999, ProgressState::Partial).percent(), Some(42));
    assert_eq!(saved(999_999, ProgressState::Partial).percent(), Some(99));
    assert_eq!(saved(0, ProgressState::Watched).percent(), None);
}
