# ADR-058 — spec-flow is deprecated

**Date:** 2026-12-10 · **Status:** accepted · **Governs:** `README.md`, `BACKLOG.md`, `.claude-plugin/` · **Related:** ADR-001, ADR-020, ADR-029, ADR-057

**Question.** Is spec-flow worth developing further?

**What changed.** Most of the engine compensates for a weaker model: fresh
subagent contexts, tier routing, prompt-cache bookkeeping, the phase machine,
an orchestrator barred from reading code. The maintainer now works with one
session on one strong model and no subagents, and expects each new model to
need this scaffolding less. Meanwhile the engine rests on harness behaviour
measured once and re-measured by nobody (B64), and much of it is unused: the
model routing of B39 was never exercised by a real run.

The proof itself is weaker than the premise needs. A unit test written by the
same model in the same change grades its own work: spec-flow checks that a
tagged test ran (ADR-001), not that it asserts anything (ADR-020), and
test-first was measured not to happen (B36).

**Decision.** Deprecate. No further work; the backlog is closed as it stands.
The plugin keeps working as it is on the commit that carries this record, and
nothing is removed from the repository.

**What outlives it.** The premise — that code written by a model is verified
outside that model's reach — matters more as models improve, not less. A
successor would keep only that, and would need none of the orchestration:

- the oracle (specs with ids, acceptance tests) and the code never change in
  the same change, and only a person approves a change to the oracle;
- the evidence is execution against the real system (B48), red on the base
  and green on the head, read from the runner's report;
- it runs in CI, blind to who or what wrote the code, so no harness change
  can disarm it.

The maintainer expects the platform to offer this, and did not start it here.

**Refused.**

- Shrinking spec-flow to that core in this repository: it would be a new tool
  under an old name, and most of this one's code would go.
- Continuing as is until a newer model settles the question: each release
  makes the scaffolding less needed and the harness dependency no safer.
