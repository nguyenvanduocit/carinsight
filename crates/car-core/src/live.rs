//! The server's last few minutes of rows, safe against re-sent and overlapping batches.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::wire::{LiveBatch, WireRow};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRow {
    pub trip_id: String,
    pub seq: u64,
    pub row: WireRow,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LiveWindow {
    capacity: usize,
    rows: VecDeque<LiveRow>,
}

impl LiveWindow {
    pub fn new(capacity: usize) -> LiveWindow {
        LiveWindow {
            capacity,
            rows: VecDeque::new(),
        }
    }

    pub fn apply(&mut self, batch: LiveBatch) {
        for (i, row) in batch.rows.into_iter().enumerate() {
            let seq = batch.seq.saturating_add(i as u64);
            if self
                .rows
                .iter()
                .any(|r| r.trip_id == batch.trip_id && r.seq == seq)
            {
                continue;
            }
            self.rows.push_back(LiveRow {
                trip_id: batch.trip_id.clone(),
                seq,
                row,
            });
        }
        while self.rows.len() > self.capacity {
            self.rows.pop_front();
        }
    }

    pub fn rows(&self) -> impl Iterator<Item = &LiveRow> {
        self.rows.iter()
    }
}
