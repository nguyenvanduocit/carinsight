//! Finished trips waiting to reach the server. Each step is idempotent on the server, so retrying is always safe.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QueueItem {
    pub trip_id: String,
    #[serde(default)]
    pub vin: String,
    #[serde(default)]
    pub profile: String,
    pub csv_done: bool,
    pub summary_done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UploadAction {
    PutCsv(String),
    PutSummary(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveQueue {
    items: Vec<QueueItem>,
}

impl ArchiveQueue {
    pub fn push(&mut self, trip_id: String) {
        self.push_profile(trip_id, crate::profile::LEGACY_VIN.into(), "legacy".into());
    }

    pub fn push_profile(&mut self, trip_id: String, vin: String, profile: String) {
        if !self.items.iter().any(|i| i.trip_id == trip_id) {
            self.items.push(QueueItem {
                trip_id,
                vin,
                profile,
                csv_done: false,
                summary_done: false,
            });
        }
    }

    /// Oldest trip first; its CSV before its summary.
    pub fn next(&self) -> Option<UploadAction> {
        let item = self.items.first()?;
        Some(if item.csv_done {
            UploadAction::PutSummary(item.trip_id.clone())
        } else {
            UploadAction::PutCsv(item.trip_id.clone())
        })
    }

    pub fn done(&mut self, action: &UploadAction) {
        let (id, csv) = match action {
            UploadAction::PutCsv(id) => (id, true),
            UploadAction::PutSummary(id) => (id, false),
        };
        if let Some(item) = self.items.iter_mut().find(|i| &i.trip_id == id) {
            if csv {
                item.csv_done = true
            } else {
                item.summary_done = true
            }
        }
        self.items.retain(|i| !(i.csv_done && i.summary_done));
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}
