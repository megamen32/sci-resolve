# sci-resolve

An evidence-backed benchmark for scholarly software identity, with an
experimental Rust CLI and library as its first reference resolver. A repository,
DOI, preprint version, software release and citation can describe different
objects. The benchmark measures typed relations without collapsing them into
one identity.

## Run

Requires stable Rust; live requests also require curl. Once built, the frozen
benchmark runs without network access. No database, LLM, account, token or server.

    cargo test --locked
    cargo run --locked -- resolve https://github.com/samtools/samtools --depth 1
    cargo run --locked -- resolve arXiv:1706.03762v7 --depth 1
    cargo run --locked -- resolve 10.48550/arXiv.1706.03762
    cargo run --locked -- benchmark benchmark/cases.jsonl --frozen > results.json
    cargo run --locked -- benchmark benchmark/cases.jsonl --live > live-results.json

JSON output contains typed nodes, claims, source endpoint, exact metadata field,
raw evidence, observed status and timestamp. Explicit source assertions are
not independent verification. Text mentions are not identity assertions.
No fuzzy merging or inference of transitive equivalence.

## Sources

- GitHub repository metadata and CITATION.cff
- DataCite DOI metadata and bounded reverse search for exact repository links
- arXiv Atom API, including versioned IDs, publication DOI and repository mentions
- Crossref DOI metadata fallback when DataCite returns 404

Optional --github-cli uses an already authenticated gh CLI for public GitHub
metadata when anonymous API quotas are exhausted. No credential is handled
by sci-resolve. The other providers still use curl.

Provider failures, missing CFF files and HTTP rate limits remain visible.
DataCite reverse search is limited to the first 25 records; not exhaustive.
arXiv requests are spaced at least three seconds apart in a process.
Graph traversal is bounded by depth and number of visited nodes.
Only recognized identifier types are retained; unsupported links are not fetched.

## Benchmark

Benchmark v0.1 contains **12 source-checked cases: 10 positive relations and two
negative checks against collapsing distinct version/concept objects**. Evidence
comes from Bioconductor, JOSS and DataCite/Zenodo, with source URLs, exact fields,
capture dates, license scope and SHA-256 hashes. Review is explicitly marked as
agent adjudication; this is not a human-reviewed or representative gold corpus.

Frozen runs replay 25 minimal HTTP response snapshots through the existing
provider parsers and resolver. Live runs repeat requests and check changes in
the cited evidence separately from retrieval failures. The old 20 smoke seeds
are preserved in `benchmark/smoke-seeds.jsonl` as historical input.

    cargo run --locked -- benchmark benchmark/cases.jsonl --frozen --baseline datacite
    cargo run --locked -- benchmark benchmark/cases.jsonl --frozen --baseline github
    cargo run --locked -- benchmark benchmark/cases.jsonl --frozen --baseline crossref
    cargo run --locked -- benchmark benchmark/cases.jsonl --predictions predictions.jsonl

Reports separate candidate-pair evaluation from open-world retrieval and include
known-edge recall, adjudicated precision, false merges, abstentions, unsupported
claims and evidence coverage. Unlisted relations remain unknown. Undefined
ratios are `null`; zero identity claims do not establish a zero false-merge rate.
The built-in resolver supplies no calibrated confidence, so high-confidence
quality cannot be inferred. Importing an external participant's predictions
does not launch or pay for an LLM.

The first frozen comparison recovers 5 of 10 positive targets with federation
and the same 5 with DataCite alone; federation uses 20 replayed HTTP requests
against DataCite's 10. See [the recorded comparison](benchmark/baseline-results.json)
and [the corpus, scoring rules and limitations](benchmark/README.md). The pilot
does not measure universal recall or justify continuing/killing the resolver
on its own. Broader coverage and independent review come before those decisions.

No new providers were added for the benchmark. The resolver does not yet accept
package IDs, SWHIDs, commits or releases as distinct input types; the corpus can
represent those identifiers without pretending the resolver supports them.
No MCP or UI. Code is MIT licensed; evidence retains its stated source license.
