# sci-resolve

Experimental Rust CLI and library for evidence-first scholarly software identity
resolution. An identifier is not an equivalence class: a repository, DOI,
preprint version, software release and citation may describe different objects.

## Run

Requires stable Rust and curl. No database, LLM, account, token or server.

    cargo test --locked
    cargo run --locked -- resolve https://github.com/samtools/samtools --depth 1
    cargo run --locked -- resolve arXiv:1706.03762v7 --depth 1
    cargo run --locked -- resolve 10.48550/arXiv.1706.03762
    cargo run --locked -- benchmark benchmark/cases.jsonl --depth 0 > results.json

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

20 smoke seeds and one version relation; not an independently curated identity
gold corpus. No precision, false-merge rate or overall recall claim. The runner
supports explicit expected edges and reports known-edge recall when available.
Offline tests cover parsing, exact reverse filtering, relation direction,
version distinction, failure reporting and traversal limits.

Next: curate a real gold corpus, measure source-only baselines, add package
registries and Software Heritage if evidence supports continuing the project.
The program does not yet resolve package IDs, SWHIDs, commit IDs, or releases
as separate input types. No MCP or UI. MIT license.
