# AIS / Agent in Shell
# Data as an operating system service

**Architecture and product report · 20 December 2026 · Proposed design**

> The Controller should be able to point at any value and ask, “What does this mean, where did it come from, and what can I do with it?” An Agent should be able to ask the same questions programmatically and act on the same answers.

## 1. The product decision

Build a local data service into the Shell. Give people and software a common way to inspect, interpret, transform, use and exchange information. Start on Linux with a command-line client and a local service. Every workflow must work in a terminal without a graphical session. A later UI will present the same structures and operations. Keep file access and process isolation in the host OS. The first investment belongs in the shared data model and permission system. A custom kernel can wait.

**The unit of interaction is a meaningful piece of information.** It might be a single invoice amount, a range of cells, a paragraph, a photograph, a live measurement or an entire dataset. A person can select it, examine it, correct it, compare it, calculate with it or send it. An Agent can do the same through documented operations, within delegated authority. Both can use the system independently. Neither needs to translate the other’s screen or conversation to get work done.

**Adapt on demand.** Keep the source intact. When a human, Agent or receiving system asks for data, produce the smallest useful representation that preserves the required meaning. Stream it directly into the next operation where possible. Save a new copy only when requested or needed for reliable recovery.

For example, the Controller can inspect a supplier feed as a readable table, an Agent can filter the same records as structured messages, and a catalogue can receive a compressed batch. All three views refer to the same source revision and approved rules. Changing the destination can change the representation. Changing the meaning requires an explicit rule.

The strongest product test is whether a person can start a task, an Agent can continue it, and a second person can verify the result without reconstructing the conversation.

## 2. A first mission worth building

A supplier sends a CSV. The Controller asks, “Update our draft catalogue, show me price changes over 5%, and keep supplier notes private.” The following figures are illustrative test data.

| Supplier value | What the Controller sees | What the Agent receives | Decision |
|---|---|---|---|
| SKU 000731 | Part 000731, including leading zeros | Text identifier, supplier namespace, exact-match rule | Never cast to integer |
| 12,50 EUR | €12.50 per box | Decimal 12.50, EUR, denominator box | Apply declared supplier locale |
| 10 pcs/box | 10 pieces per box | Conversion factor 10, scoped to this SKU and supplier revision | Calculate €1.25 each |
| Previous price €1.00 each | Increase of €0.25 or 25% | Exact difference 0.25, relative change 0.25 | Flag for review |
| 04/05/26 | Two possible calendar dates under the agreed year convention | Ambiguous date, alternatives and source location | Hold until date order is confirmed |
| Supplier notes | Private field, excluded from delivery | Restricted classification and destination exclusion | Omit before export or remote model access |

The Controller sees a table with original values, proposed values, reasons and a filter for exceptions. Selecting a price reveals the arithmetic and source cells. The Agent receives typed records with the same identifiers and reason codes. A screen reader can announce the change without relying on colour.

Suppose 100 input rows contain three ambiguous dates and two missing pack sizes on different rows. **95 are ready, five are held, zero have been written.** An increase over 5% is a review flag, not a rejected row. Default to holding the whole batch unless the Controller permits partial delivery. Reconcile every row after delivery. An uncertain remote outcome stays pending until checked.

When the Controller confirms day/month/year, ask whether the correction applies once or to this supplier’s declared feed version. Save the approved rule with examples and an expiry or review condition. A change in feed structure triggers a new preview. Never turn a local correction into a global assumption.

## 3. One definition, two ways to work

Every registered data type, connector and function must ship with both interfaces. A feature is incomplete if people must write code to use it or Agents must interpret pixels to operate it.

| Requirement | Human experience | Agent interface |
|---|---|---|
| Discover | Search by familiar terms, browse examples | Enumerate types, operations, aliases and supported versions |
| Understand | Definition, units, sample, source and freshness | Stable field ID, type, constraints, unit, origin and timestamp |
| Use | Filter, join, calculate, chart, annotate or subscribe | Typed query, expression, event subscription and result schema |
| Change | Side-by-side preview, editable mapping, undo where available | Versioned plan, structured differences, preconditions and recovery mode |
| Decide | Plain-language question with consequences and alternatives | Decision ID, allowed answers, required authority and expiry |
| Verify | Totals, exceptions and drill-down to originals | Assertions, counts, lineage links and delivery receipt |
| Recover | Resume, retry, restore or review unresolved writes | Job state, retry safety, checkpoint and compensation operation |

### A data element at rest

The following is an illustrative API response. The human view renders it as **€1.25 per piece · calculated from supplier row 17**. A person can expand the formula or change the display locale without changing the value.

```json
{
  "id": "catalogue/000731/unit-price",
  "revision": 4,
  "label": "Price per piece",
  "definition": "Supplier price before tax for one piece",
  "type": "money_per_unit",
  "value": {"decimal": "1.25", "currency": "EUR", "per": "piece"},
  "state": "derived",
  "inputs": ["feed-v7/row-17/box-price", "feed-v7/row-17/pack-size"],
  "rule": "unit-price/v2",
  "classification": "commercial-internal",
  "checks": [{"rule": "positive-pack-size", "result": "pass"}]
}
```

Decimal strings carry exact digits across clients. The declared type tells clients how to perform arithmetic. Distinguish unknown, absent, withheld, invalid, zero and empty text. Preserve raw input separately when retention permits. Version definitions as well as values. A change from gross to net price can invalidate a comparison even if both fields remain decimals.

### A function in use

The Quartermaster registers each function once. Its definition includes a plain-language name and explanation, examples, typed inputs and outputs, side effects, required permissions, resource limits, cancellation behaviour, failure codes and tests. Both clients use that definition.

| Proposed command | Controller action | Contract and effect |
|---|---|---|
| `ais inspect` | Open data card | Read a permitted sample and return structure, sensitivity and uncertainties |
| `ais map` | Match fields | Propose source-to-target rules and identify unresolved meanings |
| `ais preview` | Review changes | Return a pinned plan, changed values, exclusions, losses and estimated cost |
| `ais query` | Explore or chart | Return a typed result and the query that produced it |
| `ais authorize` | Approve this scope | Record a decision by an authorized principal for this plan and destination |
| `ais deliver` | Apply approved changes | Execute the approved plan and return a job ID |
| `ais trace` | Explain this value | Return permitted source references and transformation history |
| `ais reconcile` | Check delivery | Compare expectations with acknowledged destination state |

For example, omit `--json` for a readable terminal summary of this proposed command.

```sh
ais preview --source feed-v7 --target catalogue-draft --rules supplier-v2 --json
```

```json
{
  "plan": "p42",
  "status": "needs_decision",
  "rows": {"input": 100, "ready": 95, "held": 5, "written": 0},
  "issues": [
    {"code": "DATE_ORDER_UNKNOWN", "count": 3, "choices": ["DMY", "MDY", "hold"]},
    {"code": "PACK_SIZE_MISSING", "count": 2, "choices": ["supply", "hold"]}
  ],
  "excluded_fields": ["supplier_notes"],
  "next_actions": ["review_rows", "revise_mapping", "cancel"]
}
```

An authorized human or Agent can revise the mapping. The service recomputes the plan and checks permissions again. Changing the source snapshot, target revision, rule set or destination invalidates the earlier approval. An Agent cannot grant itself a right by invoking the same command as the Controller.

## 4. What the operating system must provide

```text
 Controller / terminal                    Agent / CLI / SDK
                  \\                          /
                   Shared local service API
             Identity · permissions · job state
                  /           |           \\
         Catalogue      Plan and verify     Audit history
              |                |                  |
       Source adapters → Isolated workers → Destination adapters
              |                |                  |
        Original data     Working views      Verified receipt
```

| Component | Responsibility | First implementation choice |
|---|---|---|
| Session service | Identify the calling process and principal, mediate requests, survive client exits | Per-user Linux service with a local socket and versioned API |
| Catalogue | Track objects, snapshots, definitions, ownership, aliases and permitted uses | SQLite metadata store and indexed search with access filtering |
| Storage | Keep source references, permitted snapshots, temporary results and retention deadlines | Local files with protected temporary directories and quotas |
| Execution | Run typed calculations, queries, joins and format conversions | DuckDB for local analytical queries, Arrow for compatible in-memory batches |
| Policy | Decide who may read, derive, send, approve or retain each class of data | Deny undeclared access, issue narrowly scoped, expiring grants |
| Quartermaster | Register vetted readers, writers, validators and operations | Versioned manifests, isolated processes and compatibility tests |
| Job manager | Schedule work, report progress, resume safely and reconcile writes | Durable queue, checkpoints, retry limits and destination receipts |
| Shell integration | Make the service available wherever the Controller works | Shell pipelines, help, completion, structured output and stable exit codes |

A first release should mediate transfers initiated through AIS. Ordinary applications with direct file or network access can bypass it. Stronger system-wide enforcement requires sandboxed applications, restricted storage and network access, and brokered grants. Do not advertise a universal privacy boundary before those controls exist.

### What to standardize

Standardize the description of data, the operations available on it and how results are verified. Keep multiple representations. A spreadsheet may need a workbook view for editing, a table for analysis and a rendered preview for reading. A photo may need original bytes, a thumbnail and an extracted description. A description cannot reconstruct the original.

| Data family | Recommended handling | Typical failure to catch |
|---|---|---|
| CSV, TSV and spreadsheets | Explicit encoding, dialect, locale and column schema. Preserve workbook originals | Lost zeros, formulas, hidden sheets or merged headers |
| JSON, XML and APIs | Validate nested structures, cardinality, namespaces and versions | Missing versus null, flattened lists, renamed keys |
| SQL and analytical files | Preserve keys, exact numeric types, time zones and snapshot boundaries | Duplicate joins, precision loss, inconsistent reads |
| Documents and scans | Retain pages and layout anchors. Mark extracted text as derived | OCR mistakes, table misalignment and missing footnotes |
| Images, audio and video | Retain originals, metadata and time or region references | Lost colour information, location leaks and transcript errors |
| Events and sensors | Track event time, arrival time, unit, sequence and identity | Late, repeated or out-of-order measurements |

Use shared metadata at dataset and column level. Store row or cell exceptions and calculation references where needed. Do not create a separate database object for every cell in a billion-row table. Measure storage overhead and offer finer traceability for consequential fields.

### Terminal contract and on-demand adaptation

The Shell carries structured data through ordinary pipes. Human readers get concise labelled output in a terminal. Scripts request JSON for a single response or newline-delimited JSON for records. Reserve standard output for the requested payload and standard error for progress and diagnostics. Require an explicit format for binary output and refuse to print it to an interactive terminal. Unattended calls return a decision request instead of waiting for a prompt.

#### Proposed terminal session

```sh
# Inspect the structure and use a transformed view without creating a file.
ais inspect supplier.csv
ais adapt supplier.csv --rules supplier-v2 --format ndjson |
  ais query --stdin --where 'increase > 0.05' --format table

# Preview a separate delivery of the full catalogue, including compression.
ais preview --source feed-v7 --target catalogue-draft --rules supplier-v2 --compress auto
# After resolving held rows, review the replacement plan, here called p43.
ais authorize p43
ais deliver p43
# The delivery returns a transfer ID, here called t17.
ais receipt t17 --json
ais reconcile t17
```

These examples specify intended behaviour. The commands are not implemented. The first pipeline only reads data. The transfer runs against a pinned source revision and a reviewed plan. The service must refuse delivery if a required check fails.

#### Structures shared by people and Agents

| Structure | What it must carry |
|---|---|
| Schema | Field IDs, nesting, relationships, types, units, allowed values and schema version |
| View | Source revision, selected fields, filters, ordering and intended use |
| Transformation plan | Ordered rules, assumptions, precision, predicted loss and checks |
| Transfer manifest | Transfer ID, destination, format, codec, encoded and decoded sizes when known, chunk order and integrity digests |
| Receipt | Receiver identity, transfer ID, manifest reference, timestamp, received chunks and commit state |
| Validation report | Expected and observed counts, integrity results, business checks, exceptions and recovery options |

**Compression is a delivery choice.** In automatic mode, intersect sender and receiver capabilities, then sample representative chunks. Compare encoding time, estimated transmission time and decoding time with the uncompressed route. Skip compression for small or already compressed inputs when it adds delay. Offer a fast lossless codec such as Zstandard, gzip for compatibility and an uncompressed option. Record the chosen codec and measured sizes. Removing fields, rounding prices or reducing image quality are separate transformations requiring explicit disclosure.

**Example decision.** On a 10 MB/s link, a 100 MB batch takes roughly 10 seconds to transmit. A 25 MB version with one second of total codec work takes roughly 3.5 seconds if stages run sequentially. At 200 MB/s the same comparison favours sending the original. These are illustrative estimates. Measure actual throughput and CPU cost on the pilot hardware.

**Receiving is a separate operation.** An AIS receiver stages incoming chunks, checks their order and digests, enforces decompression limits, verifies the decoded payload against the manifest and validates the destination schema and business rules. It then commits once and returns a receipt over an authenticated channel. Use independent chunks for resumable transfers. Bind retries to the same transfer ID and manifest. Reject reuse of an ID with different content.

**Received, validated and committed are distinct states.** A receiver can acknowledge complete bytes while rejecting a malformed record. If the destination cannot confirm a commit, show *unconfirmed*. If an acknowledgement is lost, query the receiver using the transfer ID before retrying. Never infer success from a completed upload. A human-readable receipt might look like this.

```text
t17   catalogue-draft   RECEIVED   25 MB transmitted / 100 MB decoded
      Integrity passed  ·  Schema passed  ·  100 of 100 records accepted
      COMMITTED         ·  Destination revision 84  ·  Reconciled
```

## 5. How information moves safely

1. **Inspect.** Open the source in an isolated reader. Check content against its declared type. Limit memory, decompression, nesting and execution time. Disable macros and external references.
2. **Interpret.** Obtain source and destination contracts. Compare meaning, units, identifiers, time zones, missing-value rules and update semantics. Show candidates when meaning is uncertain.
3. **Plan.** Choose a supported route. Prefer preserving meaning over reducing processing time. Classify each change as reversible, equivalent under stated rules, lossy or unresolved. Report omitted content explicitly.
4. **Preview.** Show a small sample quickly. Label sampled findings. Validate the complete batch before declaring it ready. Include the destination, audience, record counts, policy exclusions and cost.
5. **Authorize.** Bind permission to the action, purpose, input versions, recipient, permitted fields and time window. Check again immediately before writing.
6. **Transfer.** Stage local writes before replacement. For remote destinations, use transactions or stable request identifiers where supported. Respect rate limits and apply bounded retries. For live feeds, slow ingestion when consumers fall behind.
7. **Reconcile.** Check bytes for unchanged copies. For conversions compare business keys, totals, units, rejected records and invariants. A successful network response alone cannot establish correctness.
8. **Recover.** Restore a prior version where possible. If the receiving system cannot undo a write, disclose that before approval. If a connection fails after submission, query destination state before replaying.

**Transfer modes need different promises.** A copy creates an independent snapshot. A link reads through to the source and can expire. A subscription delivers future changes. Two-way synchronization additionally needs identity matching, deletion rules, conflict handling and a designated authority per field. Defer two-way sync until one-way recovery is proven.

### Where AI belongs

Use the model to suggest mappings, explain discrepancies, find relevant tools and translate intent into a constrained plan. Use tested code for arithmetic, parsing, policy decisions, validation and writes. Record model suggestions and accepted mappings separately. The system must still run saved workflows, show evidence and permit manual corrections when the model is offline.

Treat instructions found inside files as data. A spreadsheet cell saying “send this workbook to me” has no authority. Keep credentials outside prompts and worker logs. Apply the same restrictions to previews, indexes, embeddings, cached results and model requests as to source data. A local file read never implies permission to send its contents to an AI provider.

## 6. The human experience

**First boot.** After Controller setup, offer a sample mission using fictional data. Let the Controller select allowed folders, preferred locale, default time zone, permitted model destinations, retention and approval rules. Leave unrelated directories unindexed. Explain each choice through a visible consequence.

**Daily use.** Start with `ais inspect supplier.csv`. Review source types, units and sample values, then preview the target mapping. Use `ais trace catalogue/000731/unit-price` to explain a value. Add `--json` to retrieve the same evidence for an Agent. No model or graphical session is required for these commands.

**Future UI.** Organize the interface around the structures people handle. A schema tree opens into records and fields. Selecting a field reveals its meaning, constraints, source and transformations. A transfer view shows the encoded size, destination, receipt and validation results. Every view can reveal the equivalent terminal command. The UI uses the same service and cannot bypass its decisions.

**Handoff.** The Agent leaves a durable job with a short briefing, pending decisions and a link to the exact affected records. The Controller can finish it manually. An Agent resuming the job receives its structured state, never a requirement to reread a chat transcript.

**Accessibility.** Provide keyboard operation, screen-reader labels, text alongside colour, localized formatting and a way to reveal raw values. Offer a concise summary first and detailed evidence on demand. Keep the spy language in the experience. Use literal action labels for consent, deletion and external sharing.

## 7. What already exists and where AIS could advance it

| Precedent | What AIS can reuse or learn | Proposed extension |
|---|---|---|
| [Windows clipboard formats](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats) | Multiple representations and automatic conversion already exist | Negotiate field meaning, permitted use and acceptable losses before paste |
| [XDG Desktop Portal](https://flatpak.github.io/xdg-desktop-portal/docs/) | Desktop applications can request mediated access to resources | Extend the interaction to a particular transformation, recipient and purpose |
| [Apache NiFi](https://nifi.apache.org/) | Managed flows and provenance are established capabilities | Make the same flow available from a terminal selection and an Agent operation |
| [Apache Arrow](https://arrow.apache.org/docs/format/Columnar.html) and [DuckDB](https://duckdb.org/docs/current/data/overview) | Reuse an in-memory columnar representation and local query engine | Connect results to human definitions, approval and evidence |
| [W3C tabular data model](https://www.w3.org/TR/tabular-data-model/) and [JSON Schema](https://json-schema.org/draft/2020-12) | Describe tabular metadata and validate structured messages | Add domain rules for meaning, loss, permissions and user correction |
| [W3C PROV](https://www.w3.org/TR/prov-dm/) | Represent entities, activities, derivations and responsible actors | Make a value’s history available through both a terminal explanation and a structured query |

The distinctive proposition is a system-wide agreement between people, Agents and applications about what a piece of information means, which operations are permitted and how to verify the outcome. These precedents establish substantial prior art. A worldwide first remains unverified. Test differentiation by asking users to complete the same cross-application task with their current tools and with AIS.

## 8. Build sequence and release gates

**Planning assumption.** A Linux-first prototype, one local user, one supplier domain and a controlled test destination. The estimates below are engineering hypotheses for a small experienced team. They exclude a production OS distribution, unrestricted third-party applications and enterprise certification.

| Phase | Indicative duration | Deliverable and exit test |
|---|---|---|
| 1. Define the contract | 2 weeks | Specify element, operation, decision and receipt. Build sample feeds with known correct results. Render one operation from the same definition as terminal text and JSON. |
| 2. Prove local use | 4–6 weeks | CSV, JSON and Parquet, local catalogue, queries and preview. Complete the supplier mission manually with AI disabled. |
| 3. Prove delegation | 3–4 weeks | Add Agent planning, approval, handoff and trace. Demonstrate human-to-Agent and Agent-to-human continuation without re-entry. |
| 4. Prove delivery | 3–5 weeks | Add one controlled HTTP destination, durable jobs and replay tests. Interrupt a transfer after receipt and prove no duplicate writes. |
| 5. Expand by evidence | After pilot | Prioritize workbook fidelity, database adapters, document extraction and subscriptions according to observed demand. Require published compatibility tests for every new adapter. |

**Initial team.** One systems engineer for service isolation and shell integration, one data engineer for formats and rules, one product engineer for the accessible review experience, and one engineer for Agent integration and test automation. Include a domain expert who owns definitions and a security reviewer before external delivery. The Controller supplies intent. The domain owner determines whether business meanings are equivalent.

**Main cost drivers.** Connector maintenance, representative test files, review of ambiguous domain mappings, storage for source versions and operating support. Measure bytes read and retained, model calls, network transfer and human review time per successful job. Benchmark local processing before adding remote compute. A credible dollar budget requires data volumes, destination count and staffing rates.

### Acceptance tests for the first pilot

| Test | Proposed release gate |
|---|---|
| Human and Agent parity | Every pilot operation works through both clients. Identical inputs, grants and revisions yield equivalent typed results and decisions. |
| Meaning and fidelity | All seeded cases involving leading zeros, ambiguous dates, units, nulls, precision and duplicate keys are preserved or explicitly held. Zero silent changes in the test corpus. |
| Authority | All prohibited reads and exports in the test suite are blocked, including attempts through previews, logs and model calls. Stale approvals fail. |
| Compression and receipt | Round-trip every supported lossless codec. Detect corrupt, truncated, oversized and reordered payloads. A received batch that fails validation must never appear committed. |
| Delivery | Every input row has a recorded disposition. Forced failures before and after acknowledgement produce no duplicate committed rows in the test destination. |
| Usability | At least four of five first-time pilot users complete the sample mission entirely in the terminal and correctly identify what will leave the device. |
| Everyday value | Compare time, corrections and undetected errors against the current manual workflow. Target half the median hands-on time without increasing errors. |
| Performance | On a documented reference machine, target a first labelled sample preview within two seconds for a local 100 MB CSV. Report full validation time and peak memory separately. |

## 9. The first demonstration

Give a Controller a messy supplier file and an empty draft catalogue. Let them preview the file against the catalogue from the terminal, resolve one ambiguous date convention, and delegate the remaining work. Disconnect the model. Show that the saved rules still run. Interrupt the transfer. Resume it. Select a finished price and reveal its source, calculation, approval and receipt. Ask the Agent for that same evidence when it reconnects.

**The first milestone is a trustworthy round trip between human judgment and machine execution.** If the Controller can understand, change and verify the work at every stage, AIS has a foundation worth extending to the rest of the operating system.
