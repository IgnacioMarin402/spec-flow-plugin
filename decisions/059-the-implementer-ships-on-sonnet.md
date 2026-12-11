# ADR-059 — the implementer ships on Sonnet

**Date:** 2026-12-09 · **Status:** accepted · **Governs:** `agents/implementer.md` · **Related:** ADR-038, ADR-058

**Question.** B55: `haiku`'s prices are a fraction of `sonnet`'s. Does the
implementer ship on the cheaper tier?

**Measured.** Paired headless runs (`claude -p`, `--permission-mode auto`) on
the eval cart repo, the session on Opus, the implementer routed to `haiku` or
`sonnet` by the project, three a side, each pair at one effort.

- Simple milestones, on `d8d0389`: removing an item, and a unit count. All six
  reached `done`, every gate passed at its first attempt, no architect call.
  The implementer cost ≈US$0.01 on `haiku`, ≈US$0.05–0.14 on `sonnet`; whole
  runs US$1.27–1.52 against US$1.31–1.50.
- Harder milestones, on `a06b9a9`: a discount-code table, a total that
  rejects a code with a named reason, and an HTTP handler — three source files
  and three test files, planned as two milestones every time. All six reached
  `done` with `spec-flow check` green and no architect call. On `haiku`, one
  milestone in six failed its first gate on spec-trace and passed the next;
  in one run stats read two sources written with no red run of their test.
  On `sonnet`, every gate passed at its first attempt. The implementer cost
  ≈US$0.02 on `haiku`, ≈US$0.15–0.35 on `sonnet`; whole runs US$1.98–2.72
  against US$2.11–2.98, the Opus orchestrator most of each.

**Decision.** The implementer stays on `sonnet`; chosen by the maintainer
with both pairs in hand. A project that wants the cheaper tier routes it,
`{ "agents": { "implementer": "haiku" } }`, and `model-route` applies it
(ADR-058).

**Refused.**

- Shipping `haiku`: about a tenth off a run, against the one gate failure
  and the one test-first miss of the twelve runs, both on `haiku`.
