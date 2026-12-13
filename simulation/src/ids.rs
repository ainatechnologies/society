//! Stable identifiers. Ids are dense indices into the world's entity vectors and are
//! never reused, so they stay valid across save/restore and in event history.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! id_type {
    ($name:ident, $inner:ty, $prefix:literal) => {
        #[derive(
            Clone,
            Copy,
            Debug,
            PartialEq,
            Eq,
            PartialOrd,
            Ord,
            Hash,
            Serialize,
            Deserialize,
            JsonSchema,
        )]
        #[serde(transparent)]
        pub struct $name(pub $inner);

        impl $name {
            pub fn idx(self) -> usize {
                self.0 as usize
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, concat!($prefix, "{}"), self.0)
            }
        }
    };
}

id_type!(CitizenId, u32, "cit-");
id_type!(HouseholdId, u32, "hh-");
id_type!(BusinessId, u32, "biz-");
id_type!(PropertyId, u32, "prop-");
id_type!(AccountId, u32, "acct-");
id_type!(EventId, u64, "evt-");
id_type!(TxId, u64, "tx-");
