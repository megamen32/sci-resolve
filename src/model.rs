use crate::id::Id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    SameAs,
    VersionOf,
    HasVersion,
    NewVersionOf,
    PreviousVersionOf,
    IsSupplementTo,
    IsSupplementedBy,
    DescribedBy,
    Describes,
    Cites,
    IsCitedBy,
    References,
    IsReferencedBy,
    PublishedAs,
    PreferredCitation,
    DeclaredIdentifier,
    LandingPage,
    ForkOf,
    Mentions,
    Other(String),
}
impl Relation {
    pub fn follow(&self) -> bool {
        !matches!(
            self,
            Self::Cites
                | Self::IsCitedBy
                | Self::References
                | Self::IsReferencedBy
                | Self::Mentions
                | Self::Other(_)
        )
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strength {
    Declared,
    Mention,
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Evidence {
    pub provider: String,
    pub endpoint: String,
    pub field: String,
    pub value: String,
    pub strength: Strength,
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Claim {
    pub subject: Id,
    pub relation: Relation,
    pub object: Id,
    pub evidence: Evidence,
}
pub fn claim(
    subject: &Id,
    relation: Relation,
    object: Id,
    provider: &str,
    endpoint: &str,
    field: &str,
    value: &str,
    strength: Strength,
) -> Claim {
    Claim {
        subject: subject.clone(),
        relation,
        object,
        evidence: Evidence {
            provider: provider.into(),
            endpoint: endpoint.into(),
            field: field.into(),
            value: value.into(),
            strength,
        },
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub subject: Id,
    pub provider: String,
    pub endpoint: String,
    pub status: String,
    pub detail: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Batch {
    pub claims: Vec<Claim>,
    pub observations: Vec<Observation>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceGraph {
    pub seed: Id,
    pub nodes: BTreeSet<Id>,
    pub claims: BTreeSet<Claim>,
    pub observations: Vec<Observation>,
    pub visited: BTreeSet<Id>,
    pub truncated: bool,
    pub retrieved_at_unix: u64,
}
impl EvidenceGraph {
    pub fn new(seed: Id) -> Self {
        Self {
            nodes: BTreeSet::from([seed.clone()]),
            seed,
            claims: BTreeSet::new(),
            observations: Vec::new(),
            visited: BTreeSet::new(),
            truncated: false,
            retrieved_at_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
        }
    }
    pub fn merge(&mut self, batch: Batch) {
        for c in batch.claims {
            self.nodes.extend([c.subject.clone(), c.object.clone()]);
            self.claims.insert(c);
        }
        self.observations.extend(batch.observations);
    }
}
