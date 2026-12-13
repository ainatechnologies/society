//! Citizen memory. Distinguishes first-hand experience from what others told the
//! citizen and from rumours (second-hand of second-hand). Ordinary memories fade;
//! significant ones persist far longer.

use crate::citizens::Citizen;
use crate::ids::{CitizenId, EventId};
use crate::time::Tick;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum KnowledgeSource {
    /// Participated in or directly witnessed the event.
    Witnessed,
    /// Told by someone who witnessed it.
    ToldBy(CitizenId),
    /// Heard from someone who had only heard it themselves.
    Rumour,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
pub struct Memory {
    pub event: EventId,
    pub learned_at: Tick,
    /// 0..1, how present the memory is.
    pub salience: f64,
    pub source: KnowledgeSource,
    /// -1..1 emotional colour for this citizen.
    pub valence: f64,
}

pub const SIGNIFICANT: f64 = 0.7;

/// Inserts a memory unless the event is already known. When full, forgets the least
/// salient memory (if the new one is more salient).
pub fn remember(c: &mut Citizen, m: Memory) -> bool {
    if c.knows_event(m.event) {
        return false;
    }
    let cap = c.memory_capacity();
    if c.memories.len() >= cap {
        let (idx, weakest) = c
            .memories
            .iter()
            .enumerate()
            .min_by(|a, b| {
                a.1.salience
                    .total_cmp(&b.1.salience)
                    .then(a.1.learned_at.cmp(&b.1.learned_at))
            })
            .map(|(i, m)| (i, m.salience))
            .expect("capacity > 0");
        if weakest >= m.salience {
            return false;
        }
        c.memories.remove(idx);
    }
    c.mood = (c.mood + 0.1 * m.valence).clamp(-1.0, 1.0);
    c.memories.push(m);
    true
}

/// Daily fading.
pub fn decay(c: &mut Citizen) {
    for m in &mut c.memories {
        m.salience *= if m.salience >= SIGNIFICANT {
            0.998
        } else {
            0.97
        };
    }
    c.memories.retain(|m| m.salience >= 0.05);
    let cap = c.memory_capacity();
    if c.memories.len() > cap {
        c.memories.sort_by(|a, b| {
            b.salience
                .total_cmp(&a.salience)
                .then(a.event.cmp(&b.event))
        });
        c.memories.truncate(cap);
        c.memories.sort_by_key(|m| m.event);
    }
}
