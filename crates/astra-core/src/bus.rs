//! The event bus: everything that happens in ASTRA is published here.
//!
//! Events are facts ("media.started"). Continuous state (volume, monitor layout)
//! lives in the [`StateStore`](crate::StateStore) instead, so a value that changes
//! sixty times a second never floods anybody. Subscribers that fall behind lose
//! the oldest events and are told how many; the publisher never waits.
//!
//! M1 carries JSON payloads with topic constants; the typed catalogue
//! (`astra-events`, §5.4.2) replaces them when the first real services land.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;

/// Topics published today.
pub mod topics {
    pub const AGENTS_CHANGED: &str = "agents.changed";
    /// A coding agent finished, failed, or needs the user: `{ "kind": "finished" | "error" | "approval" | "question" }`.
    pub const AGENT_ALERT: &str = "agent.alert";
    pub const AUTOMATION_RAN: &str = "automation.ran";
    pub const APP_STARTED: &str = "app.started";
    pub const APP_STOPPING: &str = "app.stopping";
    pub const CONFIG_RECOVERED: &str = "config.recovered";
    pub const DISPLAY_CHANGED: &str = "display.changed";
    pub const FULLSCREEN_CHANGED: &str = "fullscreen.changed";
    /// Something happened in an integration: `{ "provider": "stripe", "success": true }`.
    pub const INTEGRATION_HAPPENED: &str = "integration.happened";
    pub const LOCALE_CHANGED: &str = "locale.changed";
    pub const MEDIA_CHANGED: &str = "media.changed";
    pub const UI_ERROR: &str = "ui.error";
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "id", rename_all = "camelCase")]
pub enum Source {
    Core,
    Platform,
    Service(String),
    Ui(String),
    Plugin(String),
    Automation(String),
    Ai,
}

#[derive(Debug, Clone, Serialize)]
pub struct Event {
    pub id: u64,
    /// Milliseconds since the Unix epoch.
    pub ts: u64,
    pub topic: String,
    pub source: Source,
    pub payload: Value,
}

const DEFAULT_CAPACITY: usize = 1024;
const RECENT: usize = 500;

#[derive(Clone)]
pub struct Bus {
    inner: Arc<Inner>,
}

struct Inner {
    tx: broadcast::Sender<Event>,
    next: AtomicU64,
    /// Last events, for the Developer Mode inspector.
    recent: Mutex<VecDeque<Event>>,
}

impl Default for Bus {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }
}

impl Bus {
    pub fn with_capacity(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self {
            inner: Arc::new(Inner {
                tx,
                next: AtomicU64::new(1),
                recent: Mutex::new(VecDeque::with_capacity(RECENT)),
            }),
        }
    }

    pub fn publish(&self, topic: &str, source: Source, payload: Value) -> u64 {
        let id = self.inner.next.fetch_add(1, Ordering::Relaxed);
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let event = Event {
            id,
            ts,
            topic: topic.to_string(),
            source,
            payload,
        };
        tracing::debug!(target: "core", topic, id, "event");
        {
            let mut recent = self.inner.recent.lock();
            if recent.len() == RECENT {
                recent.pop_front();
            }
            recent.push_back(event.clone());
        }
        // No subscriber is not an error.
        let _ = self.inner.tx.send(event);
        id
    }

    /// Subscribes to every topic starting with `prefix` ("" = everything,
    /// "media." = the media family).
    pub fn subscribe(&self, prefix: &str) -> Subscription {
        Subscription {
            rx: self.inner.tx.subscribe(),
            prefix: prefix.to_string(),
            lost: 0,
        }
    }

    pub fn recent(&self) -> Vec<Event> {
        self.inner.recent.lock().iter().cloned().collect()
    }
}

pub struct Subscription {
    rx: broadcast::Receiver<Event>,
    prefix: String,
    lost: u64,
}

impl Subscription {
    /// Next matching event; `None` once the bus is gone.
    pub async fn recv(&mut self) -> Option<Event> {
        loop {
            match self.rx.recv().await {
                Ok(e) if e.topic.starts_with(&self.prefix) => return Some(e),
                Ok(_) => continue,
                Err(broadcast::error::RecvError::Lagged(n)) => {
                    self.lost += n;
                    tracing::warn!(target: "core", prefix = %self.prefix, lost = n, "slow subscriber lost events");
                }
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    }

    /// Events this subscriber missed because it was too slow.
    pub fn lost(&self) -> u64 {
        self.lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn prefix_filtering() {
        let bus = Bus::default();
        let mut media = bus.subscribe("media.");
        bus.publish("battery.low", Source::Core, json!({}));
        bus.publish("media.started", Source::Service("media".into()), json!({"title": "x"}));
        let e = media.recv().await.unwrap();
        assert_eq!(e.topic, "media.started");
        assert_eq!(e.payload["title"], "x");
    }

    #[tokio::test]
    async fn ids_increase_and_recent_is_bounded() {
        let bus = Bus::default();
        let a = bus.publish("a", Source::Core, Value::Null);
        let b = bus.publish("b", Source::Core, Value::Null);
        assert!(b > a);
        for _ in 0..(RECENT + 10) {
            bus.publish("x", Source::Core, Value::Null);
        }
        assert_eq!(bus.recent().len(), RECENT);
    }

    #[tokio::test]
    async fn a_slow_subscriber_loses_old_events_but_never_blocks() {
        let bus = Bus::with_capacity(4);
        let mut slow = bus.subscribe("");
        for i in 0..10 {
            bus.publish("tick", Source::Core, json!(i));
        }
        let first = slow.recv().await.unwrap();
        assert_eq!(slow.lost(), 6);
        assert_eq!(first.payload, json!(6));
    }

    #[tokio::test]
    async fn publish_without_subscribers_is_fine() {
        let bus = Bus::default();
        bus.publish("nobody.listens", Source::Core, Value::Null);
    }
}
