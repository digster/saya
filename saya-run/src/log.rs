//! A program's log as lines, for a host that has no subscriber of its own (sandcastle-sim's wish
//! 10, docs/wishlists.md): the page's runner sends each line to the browser's console, where a
//! warning that went nowhere before (a full glyph atlas, a lost device) now shows.
//!
//! [`Lines`] is a `tracing` subscriber that turns each event at or above its level into one line,
//! `name target: message key=value …`, and hands it with its level to a sink. Spans aren't kept: a
//! line is its event alone. It has no clock (WebAssembly in a browser has none that `std` reads),
//! so lines carry no time; the console stamps them.
//!
//! The window's and the C interface's runners log to stderr through `tracing-subscriber`'s fmt;
//! this one is small enough that a page's module doesn't take that crate.

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicU64, Ordering};

use tracing::field::{Field, Visit};
use tracing::level_filters::LevelFilter;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

/// The level a runner logs at unless the project set up its own subscriber first.
pub const DEFAULT_LEVEL: Level = Level::INFO;

/// A subscriber that writes each event at or above `level` as one line to `sink`.
pub struct Lines<F> {
    name: &'static str,
    level: Level,
    sink: F,
    /// Spans are given ids and nothing else; every id must be new and non-zero.
    next_span: AtomicU64,
}

impl<F: Fn(Level, &str) + Send + Sync + 'static> Lines<F> {
    /// Lines that start with `name` (the program's), for events at `level` or more severe.
    pub fn new(name: &'static str, level: Level, sink: F) -> Self {
        Self {
            name,
            level,
            sink,
            next_span: AtomicU64::new(1),
        }
    }
}

impl<F: Fn(Level, &str) + Send + Sync + 'static> Subscriber for Lines<F> {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        // tracing's levels order from the most verbose up: ERROR is the smallest.
        metadata.level() <= &self.level
    }

    fn max_level_hint(&self) -> Option<LevelFilter> {
        Some(LevelFilter::from_level(self.level))
    }

    fn new_span(&self, _span: &Attributes<'_>) -> Id {
        Id::from_u64(self.next_span.fetch_add(1, Ordering::Relaxed))
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let metadata = event.metadata();
        (self.sink)(*metadata.level(), &line(self.name, event));
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}

/// `event` as one line: `name target: message key=value …`.
fn line(name: &str, event: &Event<'_>) -> String {
    let mut fields = Fields::default();
    event.record(&mut fields);
    let mut line = format!("{name} {}: {}", event.metadata().target(), fields.message);
    if !fields.rest.is_empty() {
        if !fields.message.is_empty() {
            line.push(' ');
        }
        line.push_str(&fields.rest);
    }
    line
}

/// An event's message, and its other fields as `key=value` pairs.
#[derive(Default)]
struct Fields {
    message: String,
    rest: String,
}

impl Fields {
    fn pair(&mut self, field: &Field, value: fmt::Arguments<'_>) {
        if !self.rest.is_empty() {
            self.rest.push(' ');
        }
        let _ = write!(self.rest, "{}={}", field.name(), value);
    }
}

impl Visit for Fields {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            self.pair(field, format_args!("{value:?}"));
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            let _ = write!(self.message, "{value:?}");
        } else {
            self.pair(field, format_args!("{value:?}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;

    /// What `body` logs through [`Lines`] at `level`, as (level, line) pairs.
    fn logged(level: Level, body: impl FnOnce()) -> Vec<(Level, String)> {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let sink = {
            let heard = Arc::clone(&heard);
            move |level: Level, line: &str| heard.lock().unwrap().push((level, line.to_owned()))
        };
        tracing::subscriber::with_default(Lines::new("orbit", level, sink), body);
        heard.lock().unwrap().clone()
    }

    #[test]
    fn each_event_is_a_line_with_the_program_its_target_and_its_fields() {
        let heard = logged(Level::INFO, || {
            tracing::info!(target: "saya:run", "the app's device was lost: starting it again");
            tracing::warn!(target: "orbit::text", side = 64, glyph = ?'A', "the atlas is full");
            tracing::error!(target: "orbit", reason = "no adapter");
        });
        assert_eq!(
            heard,
            [
                (
                    Level::INFO,
                    "orbit saya:run: the app's device was lost: starting it again".to_owned()
                ),
                (
                    Level::WARN,
                    "orbit orbit::text: the atlas is full side=64 glyph='A'".to_owned()
                ),
                (
                    Level::ERROR,
                    "orbit orbit: reason=\"no adapter\"".to_owned()
                ),
            ]
        );
    }

    #[test]
    fn events_below_its_level_are_left_out_and_spans_are_no_trouble() {
        let heard = logged(Level::INFO, || {
            let span = tracing::info_span!("frame", n = 3);
            let _entered = span.enter();
            tracing::debug!("read ground.jpg: 1024 bytes");
            tracing::trace!("every frame");
            tracing::info!("a frame");
        });
        assert_eq!(heard.len(), 1, "{heard:?}");
        assert!(heard[0].1.ends_with(": a frame"), "{heard:?}");
        let heard = logged(Level::DEBUG, || tracing::debug!("read ground.jpg"));
        assert_eq!(heard.len(), 1);
    }
}
