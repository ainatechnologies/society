use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::CitizenId;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Participants,
    Household,
    Workplace,
    Public,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Experienced,
    ToldBy(CitizenId),
    Rumour,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SourceKind {
    Experienced,
    ToldBy,
    Rumour,
}

impl Source {
    fn kind(&self) -> SourceKind {
        match self {
            Self::Experienced => SourceKind::Experienced,
            Self::ToldBy(_) => SourceKind::ToldBy,
            Self::Rumour => SourceKind::Rumour,
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
struct Record {
    visibility: Visibility,
    known_by: BTreeMap<CitizenId, Source>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
pub(crate) struct Memory(BTreeMap<String, Record>);

impl Memory {
    pub(crate) fn record(&mut self, fact: String, visibility: Visibility) -> bool {
        if self.0.contains_key(&fact) {
            return false;
        }
        self.0.insert(
            fact,
            Record {
                visibility,
                known_by: BTreeMap::new(),
            },
        );
        true
    }

    pub(crate) fn learn(&mut self, citizen: CitizenId, fact: &str, source: Source) -> bool {
        let Some(record) = self.0.get_mut(fact) else {
            return false;
        };
        if let Source::ToldBy(informant) = &source {
            // Repeating hearsay cannot turn it into confirmed information.
            if informant == &citizen
                || !matches!(
                    record.known_by.get(informant),
                    Some(Source::Experienced | Source::ToldBy(_))
                )
            {
                return false;
            }
        }
        if let Some(previous) = record.known_by.get(&citizen) {
            if matches!(previous, Source::Experienced)
                || (!matches!(previous, Source::Rumour) && matches!(source, Source::Rumour))
            {
                return true;
            }
        }
        record.known_by.insert(citizen, source);
        true
    }

    pub(crate) fn source(&self, citizen: CitizenId, fact: &str) -> Option<&Source> {
        self.0.get(fact)?.known_by.get(&citizen)
    }

    pub(crate) fn can_reference(
        &self,
        speaker: CitizenId,
        listener: CitizenId,
        fact: &str,
        source: SourceKind,
        can_tell: bool,
    ) -> bool {
        self.0.get(fact).is_some_and(|record| {
            record
                .known_by
                .get(&speaker)
                .is_some_and(|known| known.kind() == source)
                && (record.visibility == Visibility::Public
                    || matches!(
                        record.known_by.get(&listener),
                        Some(Source::Experienced | Source::ToldBy(_))
                    )
                    || can_tell)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hearsay_cannot_be_laundered_or_overwrite_experience() {
        let mut memory = Memory::default();
        assert!(memory.record("repairs".into(), Visibility::Public));
        let one = CitizenId(1);
        let two = CitizenId(2);
        assert!(memory.learn(one, "repairs", Source::Rumour));
        assert!(!memory.learn(two, "repairs", Source::ToldBy(one)));
        assert!(memory.learn(one, "repairs", Source::Experienced));
        assert!(memory.learn(two, "repairs", Source::ToldBy(one)));
        assert!(memory.learn(one, "repairs", Source::Rumour));
        assert_eq!(memory.source(one, "repairs"), Some(&Source::Experienced));
    }
}
