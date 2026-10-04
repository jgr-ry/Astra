//! Current state of things ("what is true now"), as opposed to events.
//!
//! Each key holds the latest value; readers can wait for changes. Writing the same
//! value twice wakes nobody.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use serde_json::Value;
use tokio::sync::watch;

#[derive(Clone, Default)]
pub struct StateStore {
    keys: Arc<Mutex<HashMap<String, watch::Sender<Value>>>>,
}

impl StateStore {
    fn sender(&self, key: &str) -> watch::Sender<Value> {
        self.keys
            .lock()
            .entry(key.to_string())
            .or_insert_with(|| watch::channel(Value::Null).0)
            .clone()
    }

    /// Returns true when the value actually changed.
    pub fn set(&self, key: &str, value: Value) -> bool {
        self.sender(key).send_if_modified(|current| {
            if *current == value {
                false
            } else {
                *current = value;
                true
            }
        })
    }

    pub fn get(&self, key: &str) -> Value {
        self.sender(key).borrow().clone()
    }

    pub fn watch(&self, key: &str) -> watch::Receiver<Value> {
        self.sender(key).subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn set_get_watch() {
        let s = StateStore::default();
        assert_eq!(s.get("volume"), Value::Null);
        let mut rx = s.watch("volume");
        assert!(s.set("volume", json!(40)));
        rx.changed().await.unwrap();
        assert_eq!(*rx.borrow(), json!(40));
        assert!(!s.set("volume", json!(40)), "same value is not a change");
        assert_eq!(s.get("volume"), json!(40));
    }
}
