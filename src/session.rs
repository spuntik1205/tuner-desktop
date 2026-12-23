//! What was playing when Tuner closed, so the next start can pick it up again.

use crate::model::{RepeatMode, Track};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSession {
    pub queue: Vec<Track>,
    pub queue_index: Option<usize>,
    pub shuffle_enabled: bool,
    pub shuffle_order: Vec<usize>,
    pub repeat_mode: RepeatMode,
    pub position_ms: u64,
    /// See `QueueOrigin`.
    pub playlist_id: Option<String>,
    pub seeds: Vec<String>,
}

impl SavedSession {
    /// The session if its indices make sense for its queue.
    pub fn validated(mut self) -> Option<Self> {
        let current = self.queue_index?;
        if current >= self.queue.len() {
            return None;
        }
        let mut order = self.shuffle_order.clone();
        order.sort_unstable();
        if !order.is_empty() && !order.iter().copied().eq(0..self.queue.len()) {
            self.shuffle_order.clear();
            self.shuffle_enabled = false;
        }
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_sessions_are_rejected_or_repaired() {
        let track = |id: &str| Track { id: id.into(), ..Default::default() };
        let session = |index, order: &[usize]| SavedSession {
            queue: vec![track("a"), track("b")],
            queue_index: index,
            shuffle_enabled: true,
            shuffle_order: order.to_vec(),
            ..Default::default()
        };
        assert!(session(None, &[]).validated().is_none());
        assert!(session(Some(2), &[]).validated().is_none());
        assert_eq!(session(Some(1), &[1, 0]).validated().unwrap().shuffle_order, [1, 0]);
        let repaired = session(Some(1), &[1, 7]).validated().unwrap();
        assert!(repaired.shuffle_order.is_empty() && !repaired.shuffle_enabled);
    }
}
