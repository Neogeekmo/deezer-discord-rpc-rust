use serde::Serialize;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    Tracker,
    Ad,
    Security,
}

#[derive(Serialize)]
struct Record {
    at: u64,
    host: String,
    reason: Reason,
}

pub struct Journal {
    pub trackers: Cell<bool>,
    rows: RefCell<VecDeque<Record>>,
    total: Cell<u64>,
}

impl Journal {
    pub fn new(enabled: bool) -> Self {
        Self {
            trackers: Cell::new(enabled),
            rows: RefCell::default(),
            total: Cell::new(0),
        }
    }
    #[cfg(any(windows, test))]
    pub fn blocked(&self, raw: &str) -> bool {
        let Some((host, reason)) = crate::policy::block_reason(raw, self.trackers.get()) else {
            return false;
        };
        let at = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let mut rows = self.rows.borrow_mut();
        if rows.len() == 100 {
            rows.pop_back();
        }
        rows.push_front(Record { at, host, reason });
        self.total.set(self.total.get().saturating_add(1));
        true
    }
    pub fn clear(&self) {
        self.rows.borrow_mut().clear();
        self.total.set(0);
    }
    pub fn total(&self) -> u64 {
        self.total.get()
    }
    pub fn data(&self) -> serde_json::Value {
        serde_json::json!({"total":self.total(),"rows":&*self.rows.borrow()})
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn journal_is_bounded_and_forgets_all_request_details() {
        let j = Journal::new(true);
        assert!(!j.blocked("https://www.deezer.com/home"));
        for _ in 0..107 {
            assert!(j.blocked("https://www.google-analytics.com/secret?token=private#fragment"));
        }
        assert_eq!(j.total(), 107);
        let data = j.data();
        assert_eq!(data["rows"].as_array().unwrap().len(), 100);
        for term in ["secret", "private", "fragment", "token"] {
            assert!(!data.to_string().contains(term));
        }
        j.trackers.set(false);
        assert!(!j.blocked("https://google-analytics.com/a"));
        assert!(j.blocked("https://api.github.com/"));
        j.clear();
        assert_eq!(j.total(), 0);
        assert!(j.rows.borrow().is_empty());
    }
}
