# Canonical root provenance

The author serializes the decisions from Pass 3 using the claim IDs and
source assertions from Pass 1. Each entry in `canonical-claims.json` has
exactly three fields. The array may be empty.

```json
[
  {"claim_id":"C1","outcome":"APPLY","sources":["rules@1:2"]},
  {"claim_id":"C2","outcome":"FLAG","sources":[]}
]
```

Allowed outcomes are `APPLY`, `REJECT`, `FLAG` and `WITHDRAWN`. Each claim ID
must begin a top-level item such as `- C1 — ...` in the corresponding triage
section. Use `## WITHDRAWN` only for a recorded withdrawal. HOUSEKEEPING
records internal consolidation. Sync-only wording corrections do not create
additional substantive roots. Never assign ratings or deduplicate again.

Use `lane@round:finding-id` for attributable reviewer assertions and
`run@relative-report.json#exact-failing-test-id` for runner evidence.
Omit ambiguous links and use an empty array when attribution is unavailable.
Never manufacture a finding ID or round for free-form input.

Run from the repository root. For a chunk append
`--scope <FILE_LIST|chunk.json>` with the same manifest used during preparation.
The ledger starts with `**Mode**: pr` followed by
`**Scope Hash**: <SCOPE_HASH>` for a chunk. Omit the scope header and argument
for branch and plan runs.

```sh
python3 "$SKILL_DIR/scripts/root_provenance.py" \
  --claims "$RUN_ROOT/canonical-claims.json" --triage "$RUN_ROOT/triage.md" \
  --output "$RUN_ROOT/provenance.md"
```

Stop on invalid fields, duplicate IDs or sources, unknown outcomes,
disagreement with triage or scope mismatch. Append the generated block
unchanged. The example above produces this block.

```markdown
## Root cause provenance

| claim_id | outcome | sources |
|---|---|---|
| C1 | APPLY | ["rules@1:2"] |
| C2 | FLAG | [] |
```

Use `parse_provenance(text)` to validate and read the table. It returns
`None` when absent. JSON source cells preserve opaque test IDs with commas
or escaped pipes. The reader also accepts older comma-separated cells.
Use `provenance_scope(text)` to obtain the adjudication namespace. Verify
each linked source against that namespace before using it.
