//! Port traits. Side effects live behind these.
//!
//! Add a port when core needs a side effect that doesn't have one yet.
//! Never add side effects outside a port.

pub trait Clock {
    fn now(&self) -> std::time::SystemTime;
}

pub trait Store {
    fn get(&self, key: &str) -> Option<String>;
    fn set(&self, key: &str, value: &str);
}
