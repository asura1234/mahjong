# Full-review procedure

Execute this procedure only from section 5 of the [entrypoint](../SKILL.md),
with its captured context and section 1 verification boundary. Follow the
[probe rules](../guide.md#write-behavioral-suspicion-as-a-test-first-then-as-a-finding).
GOTO REPORT continues at section 7 of that entrypoint.

```text
IF MODE == full:
  IF TARGET_KIND == scope:
    Review every declared whole committed file across all 9 dimensions, including code absent from
    the branch diff. Record any incomplete coverage explicitly. Declared new probe paths have no
    committed code yet. Only dimensions 2 / 3 / 7 write and run red probes, restricted to SCOPE_TEST_FILES.
  ELSE:
    Inspect the non-plan diff, partition goal-serving and out-of-goal slices, and read every eligible
    goal-serving touched file in full. For out-of-goal slices, inspect only enough evidence to establish
    purpose, cumulative size, and affected paths for dimension 6.
  Use only direct callers, tests, and applicable architecture sources of truth as the upstream/downstream evidence needed for judgment.
  Untouched modules with no direct contract relationship do not enter finding scope.

  IF runtime supports subagent dispatch AND delegation is authorized:
    Limit delegation to this round and the permissions in section 1.
    Split the 9 dimensions into the fewest necessary groups by diff size:
      structure = 1, 6, 8
      correctness = 2, 3, 7
      hygiene = 4, 5, 9
    Use at most one subagent per group. The main agent may cover small changes serially.
    Every **dimension-group** subagent must (except the fresh-eyes subagent, see below):
      - Read($SKILL_DIR/../_mahjong/docs/guides/code-review-guide.md) and applicable target architecture documents
      - review only its assigned dimensions
      - Read DIFF_SNAPSHOT and eligible committed files in full. Use SCOPE_SNAPSHOT for scoped content.
        For dimension 6 judge only the purpose and size of independent changes.
      - obey §1 VERIFICATION BOUNDARY: only the correctness group proves a suspicion — a focused failing test or an isolated
        reproduction at the reviewed head. Write only agreed test files. Run no quality gates.
        Structure and hygiene groups are read-only.
      - the main agent first assigns disjoint test files with author approval. Use behavior-based test names.
        In scope mode each probe assignment is a subset of SCOPE_TEST_FILES. All groups receive the same
        SCOPE_FILE / SCOPE_SNAPSHOT, whole-file target, and permissions, including fresh-eyes.
        SCOPE_TEST_FILES=none means read-only for everyone.
      - the main agent passes locked_goal / non_goals / archived_decisions and a narrow task. The structure group additionally
        does only dimension 6 classification on out-of-goal changes. Other groups stop investigating any unrelated item.
      - return raw candidates: path:line / dimension / observation / evidence / impact / optional remediation

    **You must also dispatch one fresh-eyes subagent** (rationale in guide.md "Delegation and independent coverage"):
      - its ground truth is **verbatim identical** to the other groups: the same DIFF_SNAPSHOT, the same locked_goal /
        non_goals, archived decisions, scope and eligible files. Omit the checklist.
      - it **must** read guide.md "Write behavioral suspicion as a test first, then as a finding"
      - it **must not** read the rest of guide.md, code-review-guide.md, architecture checklists,
        the dimension list, or any prior-round review
      - §1 and the guide's proof boundary apply to it **in full**, without loosening a single word
    A platform review tool may supply additional candidates only within the same target and permissions.
    All sources return only candidates. The main reviewer writes a single review.md.
    The main agent re-verifies each against source and goal relevance, deduplicates by location + semantic root cause, discards out-of-scope items outside dimension 6 and nitpicks,
    then closes all subagents of this round.
  ELSE:
    The main agent covers the 9 dimensions serially.

  GOTO REPORT
```
