# Software identity benchmark v0.1

This pilot contains **12 adjudicated candidate edges: 10 positive and 2 negative**,
covering seven software projects. It is an executable specification of relation
semantics and a small source audit, not a representative estimate of resolver
quality. All labels were checked by an agent against explicit primary-source
metadata on 2026-12-14; **none is represented as independently human reviewed**.
The original 20 unlabelled smoke seeds are preserved in `smoke-seeds.jsonl` and
are not precision ground truth.

## Run

From the repository root:

```sh
# Execute the actual resolver against saved HTTP inputs, with no network.
cargo run --locked -- benchmark benchmark/cases.jsonl --frozen

# Execute it against current public services and check evidence drift.
cargo run --locked -- benchmark benchmark/cases.jsonl --live

# Compare the same cases and traversal budget against existing source subsets.
cargo run --locked -- benchmark benchmark/cases.jsonl --frozen --baseline github
cargo run --locked -- benchmark benchmark/cases.jsonl --frozen --baseline datacite
cargo run --locked -- benchmark benchmark/cases.jsonl --frozen --baseline crossref
```

To score predictions exported by another system, use:

```sh
cargo run --locked -- benchmark benchmark/cases.jsonl --predictions predictions.jsonl
```

Each prediction line is one edge. `seed` is required and identifies the query
that produced the edge. An edge returned for another seed cannot recover this
query's gold target. For example:

```json
{"seed":"doi:10.5281/zenodo.60943","subject":"doi:10.5281/zenodo.60943","relation":"version_of","object":"doi:10.5281/zenodo.705645","evidence":[],"confidence":0.95}
```

An evidence item uses `source`, `field`, and `excerpt_sha256`. A matching
reviewed assertion can establish evidence support. Empty evidence is accepted so missing support can be
measured. `confidence` is optional and, if present, must be between 0 and 1;
source assertions alone are not assigned an invented numerical confidence.

The default baseline is `federation`. Benchmark runs default to depth 0; existing
`--depth N`, `--max-nodes N`, and `--no-reverse` traversal controls remain available.
Depth 0 still includes source calls made while resolving each seed, including
DataCite reverse lookup for GitHub seeds. It does not recursively resolve the
identifiers discovered from those responses.

`--fixtures PATH` selects a replay file; the default is `fixtures/http.jsonl`
adjacent to the corpus. The supplied capture covers the default depth. A deeper
run needs corresponding additional inputs: a missing fixture is an explicit
failure, never a request to the live network or an invented empty response.
`--github-cli` may be used for live requests with an already configured `gh`.
JSON output includes the run configuration so that unlike budgets and source
subsets can be identified before comparison.

Gold evidence and HTTP replay inputs have different purposes. `cases.jsonl`
contains the adjudicated assertions and their provenance. The replay file
contains input metadata for the resolver's existing providers. Gold edges must
never be converted into resolver predictions. These changes do not add a
Bioconductor, JOSS, PyPI, OpenAlex, or Software Heritage provider.

## Relation and label contract

An edge is the ordered triple `(subject, relation, object)`. Equivalent surface
forms of a DOI or repository URL can be normalized, but versions, relation
direction, and entity level must survive normalization. Within the gold
vocabulary only `same_project_as` is symmetric. The gold vocabulary excludes a
generic `same_as`. Legacy `same_as` predictions are also deduplicated
symmetrically to avoid counting both orientations of one identity assertion;
they remain a distinct relation and cannot earn positive `same_project_as`
credit.

| Relation | Direction and scope |
| --- | --- |
| `same_project_as` | Project to project: the same logical software project at the same abstraction level. It does not collapse releases, publications, or archive objects. |
| `repository_of` | Repository to the named software project it implements. |
| `distribution_of` | Registry distribution to its software project. |
| `version_of` | Specific release or version to its project or version-family concept. |
| `archived_as` | Object to the identifier of its archival representation, with the archived object's scope retained. |
| `described_by` | Software implementation to the publication that describes it. |
| `published_version_of` | Published journal article to its preprint. |
| `fork_of` | Separate development lineage to its source project or repository. |

| Label | Meaning |
| --- | --- |
| `positive` | Explicit source evidence supports this precise relation. |
| `negative` | Explicit evidence and the stated entity-level constraint rule out this relation. |
| `ambiguous` | Evidence conflicts or cannot select a unique interpretation. |
| `unknown` | The relation has not been established; absence of evidence is not a negative label. |

The first corpus has no unknown or ambiguous cases. The schema accepts them for
future additions. The two negatives below constrain identity at release level;
they do not assert that the releases belong to unrelated projects. An alternate
relation is not automatically false merely because it is absent from the corpus.

Each JSONL row contains:

- `id`, `seed`, `subject`, `relation`, `object`, and `label`;
- `subject_level`, `object_level`, `rationale`, and `review_status`;
- an `evidence` array with `source`, `field`, `excerpt`, `excerpt_sha256`,
  `captured_at`, `license`, and an optional live-check `selector`.

`seed` is a supported resolver input, currently the subject. Gold objects may
include a registry identifier such as `bioconductor:limma`, even when the current
resolver cannot return it. That is a measurable coverage gap rather than a
reason to remove the case. In these two registry cases, the Bioconductor
identifier names the unversioned software package project, not a particular
package tarball.

The evidence hash is SHA-256 over the **exact UTF-8 excerpt**. DataCite excerpts
are compact JSON with sorted object keys and preserved string contents; their
`field` records the original `attributes.relatedIdentifiers[N]` position.
Bioconductor and JOSS excerpts are the exact URL values of their named links.
A selector allows a live check to find the assertion semantically when an array
index moves. The live comparison of a DataCite relation uses the three core
fields (`relationType`, `relatedIdentifier`, `relatedIdentifierType`); this
semantic projection is separate from the complete captured-excerpt hash. Captured metadata is an assertion by the source, not a proof that
the upstream source can never be wrong.

## The 12 cases

| Case ID | Assertion or protected distinction | Primary evidence |
| --- | --- | --- |
| `bioconductor-limma-repository` | SmythLab/limma is a repository of the limma software package project. | [limma](https://bioconductor.org/packages/limma/), `URL` |
| `bioconductor-deseq2-repository` | thelovelab/DESeq2 is a repository of the DESeq2 software package project. | [DESeq2](https://bioconductor.org/packages/DESeq2/), `URL` |
| `joss-recipies-description` | ReciPies implementation is described by JOSS article 09261. | [JOSS](https://joss.theoj.org/papers/10.21105/joss.09261), `Software repository` |
| `joss-kmhelpers-description` | kmhelpers implementation is described by JOSS article 11287. | [JOSS](https://joss.theoj.org/papers/10.21105/joss.11287), `Software repository` |
| `joss-sourmash-description` | sourmash implementation is described by JOSS article 06830. | [JOSS](https://joss.theoj.org/papers/10.21105/joss.06830), `Software repository` |
| `zenodo-umap-first-version` | DOI 60943 is a version of concept DOI 705645. | [DataCite](https://api.datacite.org/dois/10.5281/zenodo.60943), `IsVersionOf` |
| `zenodo-umap-second-version` | DOI 800648 is a version of the same concept 705645. | [DataCite](https://api.datacite.org/dois/10.5281/zenodo.800648), `IsVersionOf` |
| `zenodo-artifact-lifecycle-version` | Artifact Lifecycle Lab DOI 22009399 is a version of concept 21711431. | [DataCite](https://api.datacite.org/dois/10.5281/zenodo.22009399), `IsVersionOf` |
| `zenodo-kmhelpers-version` | Archive DOI 23888768 is a version of concept 23730969. | [DataCite](https://api.datacite.org/dois/10.5281/zenodo.23888768), `IsVersionOf` |
| `zenodo-sourmash-version` | Archive DOI 11557883 is a version of concept 595354. | [DataCite](https://api.datacite.org/dois/10.5281/zenodo.11557883), `IsVersionOf` |
| `zenodo-umap-distinct-release-identity` | Identity must not collapse release DOI 60943 into release DOI 800648. Both are separately enumerated instances of the same concept. | Both release records and [concept 705645](https://api.datacite.org/dois/10.5281/zenodo.705645), reciprocal `HasVersion` |
| `zenodo-umap-release-concept-identity` | Identity must not collapse a concrete release, 60943, into the family of releases, 705645. | Release and concept records, reciprocal `IsVersionOf` / `HasVersion` |

All shortened numeric identifiers in this table are under `10.5281/zenodo.`;
the corpus contains complete identifiers. The initial relation coverage is
2 repository edges, 3 descriptive-publication edges, 5 version edges, and
2 identity prohibitions. Other relation types remain unmeasured.

### Why these cases need careful labels

- **Version names are not identity evidence.** The [Zenodo DOI versioning
  example](https://support.zenodo.org/help/en-gb/1-upload-deposit/97-what-is-doi-versioning)
  uses illustrative version names. The labels above come from live DataCite
  `IsVersionOf` / `HasVersion` relations, not from copying those names.
- **A software archive link may name a concept.** ReciPies' JOSS archive DOI
  `15863617` has `HasVersion` metadata even though its record also has a version
  string. It is not labelled as a specific archived release in this corpus.
- **A cited concept and an archived release may differ legitimately.** JOSS
  kmhelpers names DOI `23888768`; that record explicitly belongs to concept
  `23730969`. A repository, paper, release, and concept are different nodes.
- **Repeated source assertions are one edge.** Artifact Lifecycle Lab has two
  `IsVersionOf` entries for the same concept. Their additional optional fields
  differ. This is not two recovered positives.
- **A replication package may include software and research data.** DataCite
  explicitly classifies Artifact Lifecycle Lab as `Software`. The gold edge
  states version-family membership only; it does not equate every enclosed
  dataset with the software project.

The [DataCite relation definitions](https://datacite-metadata-schema.readthedocs.io/en/4.7/appendices/appendix-1/relationType/)
provide the direction and instance semantics used for version relations.

## Metrics and their limits

The report exposes two views of the same predictions. `retrieval` scores all
returned edges. `closed_candidate` retains only claims for annotated candidate
pairs; it is a pair-filtered diagnostic of retrieval, **not an independent
pair-classification experiment**. The scope is
`seed_scoped_recall_unique_triple_precision`: recovery is evaluated against
`(seed, subject, relation, object)` targets, while precision and returned-edge
counts deduplicate the same normalized triple across queries and citations.
A correct edge returned for the wrong seed cannot increase known-edge recall.

The primary recovery measure is `known_edge_recall`: distinct recovered positive
query targets divided by the known positive query targets in the selected
evaluation scope. A target is `(seed, subject, relation, object)`; the same edge
tested from a different seed is a different retrieval target. Its denominator
is 10 for this complete corpus. It is not recall over all identifiers or all
true relations in scholarly infrastructure.

`precision_adjudicated` considers only returned claims that have an applicable
positive or negative adjudication. Unknown, ambiguous, and wholly unlabelled
returned edges remain in the review queue, not the false-positive denominator.
`unknown_predictions` is the unadjudicated total; `ambiguous_predictions` is
a subset of that total rather than an additional disjoint count. Each rate
must retain its denominator. A zero denominator
produces an undefined/null rate, not a perfect score.

`false_merges` counts identity claims that contradict an explicit identity
negative. High-confidence false-merge reporting is conditional on both the
confidence threshold of 0.9 and available adjudications. Only explicit imported
prediction confidences enter this measure; the reference resolver supplies none.
A resolver that emits no
identity claims has no measured identity-claim precision; a zero false-merge
count is not evidence that it safely handles collisions. Unadjudicated hard
identity claims remain visible as an unsupported-identity review queue.

The reference resolver does not emit explicit pair-rejection decisions.
Abstention is distinct from rejection. A missing positive edge is a
recall miss. Silence on a negative pair is not an explicit correct rejection.
Claims with the wrong relation or direction must not earn positive recall.
Case-level decisions and open-world returned-edge accounting should be read
separately, especially when several cases share the same seed.

Evidence scoring is limited by the evidence that has actually been reviewed.
A gold source/field/hash match is reproducible support. A citation to another
source may still be correct, but needs its own adjudication; a different URL
alone does not prove a false or unsupported claim. Keep a gold-evidence-match
measure distinct from a claim of exhaustive evidence correctness.

API-call counts, latency, traversal depth, returned unknown edges, and coverage
are operational measures. Frozen latency is replay performance, not upstream
API latency. Service failures and missing fixtures must be visible alongside
recall, so an unavailable provider cannot be mistaken for an abstaining model.

## Frozen inputs and live drift

Frozen mode exercises the reference resolver with saved input responses. It
supports comparisons between existing provider subsets and catches regressions
without changing the truth labels or consulting the network.

Live mode compares current evidence with the captured assertion and preserves
the result for review. A timeout, authentication challenge, rate limit, or HTTP
error is **unavailable evidence**, not a changed truth label. An unrecognizable
page or invalid source schema is also unavailable: the extractor cannot establish
what happened to the assertion. A recognized source that explicitly omits the
selected assertion, such as an empty relation array, is changed. Reordered JSON
fields or relation arrays are not semantic drift. Changed or missing assertions
need review; the live check must not overwrite gold labels automatically.

Drift checks the recorded link or relation fields, not every statement in a case
rationale or every upstream metadata field. A change to an optional resource
type or an unrecorded licensing statement may require a separate corpus review
even when the core relation is unchanged.

Snapshots contain the minimal metadata needed by their corresponding provider
or gold assertion. They omit full article text, source archives, file downloads,
and personal email addresses. Provider response omissions and captured HTTP
errors should be documented in the replay record rather than disguised as an
upstream statement.

## Attribution and licensing

- **DataCite metadata:** `CC0-1.0`, per the [metadata harvesting
  policy](https://support.datacite.org/docs/harvesting-datacite-doi-metadata).
  Zenodo likewise [licenses metadata under CC0, except email
  addresses](https://about.zenodo.org/policies/). A software license in
  `rightsList` describes the deposited object and is not the metadata license.
- **JOSS named links:** `CC-BY-4.0`. Each source page identifies its article,
  authors, and this license. The case evidence retains the source URL for
  attribution; no paper text is republished here.
- **Bioconductor named links:** `NOASSERTION` for metadata licensing. Only
  factual identifier/URL values are retained. The package's GPL/LGPL license
  is not presented as a verified license for the website's metadata.

`review_status: "agent_adjudicated"` describes how these labels were produced.
Independent human review, disputed decisions, and corrected annotations should
be recorded explicitly in later corpus revisions. Changing an assertion or
excerpt requires a new capture date and corresponding hash, with the reason
recorded in version control.

## Recorded pilot results, 2026-12-14

The [recorded results](baseline-results.json) retain the corpus and fixture
hashes, source-code hashes, commands, budgets, metric denominators, and outcomes
for every case. The four frozen runs completed with no missing inputs, provider
errors, or network requests.

| Participant | Recovered positive targets | Returned unique edges | Unadjudicated edges | Replayed HTTP requests |
| --- | --- | --- | --- | --- |
| Reference federation | 5 / 10 | 9 | 4 | 20 |
| DataCite only | 5 / 10 | 7 | 2 | 10 |
| GitHub metadata + CFF only | 0 / 10 | 2 | 2 | 10 |
| Crossref only | 0 / 10 | 0 | 0 | 5 |

The five recovered targets are the explicit DataCite version relations. Both
Bioconductor repository edges and the three JOSS `described_by` edges remain
unrecovered. For sourmash the resolver returns a `preferred_citation` edge;
the evaluator preserves that predicate rather than relabelling it to satisfy
the gold relation.

Federation and DataCite each have adjudicated precision 5 / 5. This does not
establish that every returned edge is correct: respectively four and two
additional edges have not been adjudicated in this corpus. The other participants
have `null` precision because they return no adjudicated claims. All four have
zero false-merge counts and **null false-merge rates**, because none asserts an
adjudicated identity claim.

On this selected pilot, federation adds HTTP operations and unadjudicated edges
without increasing known-edge recall over DataCite alone. This is a result for
these cases and this depth, not a general ranking of scholarly infrastructures.
In particular, the five DOI seeds are Zenodo records; the Crossref control's
zero recovery is not a representative test of Crossref.

The [live acceptance report](recorded-runs/live-2026-12-14.json) is deliberately
retained as an **incomplete** run, with exit status 1. It attempted 20 resolver
requests and 11 additional, cached evidence requests. Six resolver runs
encountered connection timeouts; evidence checks yielded 13 unchanged and three
unavailable results, with no changed assertion among the available checks.
Its recovery score is excluded from the quality comparison. This demonstrates
that partial network execution remains visible instead of becoming successful
abstention or a falsely complete benchmark.

## Next decision gate

Expand to approximately 30 carefully reviewed cases before drawing a strategic
conclusion. Add cross-registry aliases, name collisions, forks, archival-object
scope, publication/preprint direction, and genuinely unknown or conflicting
cases. Do not turn a name match into a positive or the absence of a link into a
negative. Keep families and related versions grouped when later defining train,
development, and test splits.

Compare at least three baselines with equal public input access and traversal
budgets. The existing source subsets are the first reproducible controls.
OpenAlex, a reconciliation pipeline, and an external agent need adapters to the
prediction format and their own recorded runs; they have not been run merely
because this corpus exists. An external model run must record model/version,
tools, costs, and provenance.

Continue resolver development only if the measurements show additional useful
coverage without unsafe merges, repeatable upstream conflicts that need
reconciliation, or an evidence-validation gap. If a single source or agent
covers the task reliably, retain the corpus and evaluator as the independent
benchmark rather than adding providers to justify the resolver's existence.
