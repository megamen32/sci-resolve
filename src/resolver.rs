use crate::{
    http::Fetch,
    id::Id,
    model::{Batch, EvidenceGraph},
    providers::{arxiv, combine, crossref, datacite, github},
};
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub depth: usize,
    pub max_nodes: usize,
    pub reverse: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            depth: 1,
            max_nodes: 12,
            reverse: true,
        }
    }
}
pub fn lookup<F: Fetch>(http: &F, id: &Id, options: Options) -> Batch {
    match id {
        Id::Github(repo) => combine([
            github::fetch(http, id, repo),
            if options.reverse {
                datacite::reverse_fetch(http, id)
            } else {
                Batch::default()
            },
        ]),
        Id::Doi(doi) => {
            let dc = datacite::fetch(http, id, doi);
            if dc.observations.iter().any(|o| o.status == "http_404") {
                combine([dc, crossref::fetch(http, id, doi)])
            } else {
                dc
            }
        }
        Id::Arxiv(value) => arxiv::fetch(http, id, value),
    }
}
pub fn resolve<F: Fetch>(http: &F, seed: Id, options: Options) -> EvidenceGraph {
    resolve_with_lookup(seed, options, |id| lookup(http, id, options))
}

/// Share the same traversal limits with source-only benchmark participants.
pub fn resolve_with_lookup(
    seed: Id,
    options: Options,
    mut lookup_node: impl FnMut(&Id) -> Batch,
) -> EvidenceGraph {
    let mut graph = EvidenceGraph::new(seed.clone());
    let mut queue = VecDeque::from([(seed, 0usize)]);
    while let Some((id, depth)) = queue.pop_front() {
        if graph.visited.contains(&id) {
            continue;
        }
        if graph.visited.len() >= options.max_nodes {
            graph.truncated = true;
            break;
        }
        graph.visited.insert(id.clone());
        let batch = lookup_node(&id);
        if depth < options.depth {
            // Follow only claims touching the current node. Reverse lookup may
            // also return other claims for a matched record; retain them but
            // don't expand unrelated edges at this step.
            let neighbors = batch
                .claims
                .iter()
                .filter(|c| c.relation.follow())
                .filter_map(|c| {
                    if c.subject == id {
                        Some(c.object.clone())
                    } else if c.object == id {
                        Some(c.subject.clone())
                    } else {
                        None
                    }
                });
            queue.extend(neighbors.map(|n| (n, depth + 1)));
        }
        graph.merge(batch);
    }
    graph
}
