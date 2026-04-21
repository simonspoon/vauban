//! Default store implementation. Swap per deploy.

use crate::ports::Store;
use std::collections::HashMap;
use std::sync::Mutex;

pub struct MemoryStore {
    inner: Mutex<HashMap<String, String>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self { inner: Mutex::new(HashMap::new()) }
    }
}

impl Default for MemoryStore {
    fn default() -> Self { Self::new() }
}

impl Store for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.inner.lock().ok()?.get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.insert(key.to_string(), value.to_string());
        }
    }
}
