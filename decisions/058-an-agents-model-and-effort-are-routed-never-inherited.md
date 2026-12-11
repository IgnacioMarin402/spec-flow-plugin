# ADR-058 — an agent's model and effort are routed, never inherited from the session

**Date:** 2026-12-07 · **Status:** accepted · **Governs:** `engine/agents/mod.rs`, `engine/hooks/guards/model_route.rs`, `engine/hooks/guards/orchestrator_scope.rs`, `engine/repo/canrun.rs`, `engine/cli/models.rs`, `agents/implementer.md`, `commands/models.md`, `REFERENCE.md` · **Supersedes:** ADR-015 where it lets an agent inherit the session's effort and says a project cannot set one · **Extends:** ADR-014, ADR-049

**Question.** B39: does a project route effort, and from what? The maintainer
added the constraint that settled it: an agent's model and effort may be
edited, but never come from the session that orchestrates the run.

**Measured.** Claude Code 2.1.337, a probe plugin whose agent declares
`model: haiku`, `effort: low`, the session at `effortLevel: high`, read back
from the agent's own `SubagentStop` payload and transcript:

1. as declared: haiku, low;
2. an agent declaring no effort: haiku, **high** — the session's;
3. the orchestrator passing `model: opus, effort: max` on the spawn: **opus,
   max**;
4. as 3, with a PreToolUse hook writing `haiku`, `low` over it: haiku, low;
5. as 4, with `CLAUDE_CODE_EFFORT_LEVEL=medium`: haiku, **medium** — no hook
   writes over it;
6. as 4, with `CLAUDE_CODE_SUBAGENT_MODEL=sonnet`: haiku;
7. that variable alone: haiku — it moved nothing.

So the session reached an agent three ways: an effort the agent did not
declare, a model or effort the orchestrator put on the spawn, and
`CLAUDE_CODE_EFFORT_LEVEL`. `model-route` rewrote a spawn's model only when
the project re-routed it, and passed every other spawn's own choice through.

**Decision.**

- Every agent declares its effort. The implementer, the one that inherited,
  declares `medium`, what it ran at on the runs measured for B40.
- A project routes either half: an `agents` entry is a tier, as before, or
  `{ "model": <tier>, "effort": <level> }` with either key.
- `model-route` writes the resolved model and effort into every spawn of this
  plugin's agents — the project's route, else the frontmatter — over whatever
  the spawn asked for, and logs a spawn that asked for something else.
- `CLAUDE_CODE_EFFORT_LEVEL`, set to a level in the environment or a settings
  `env` block, refuses a run's start, as ADR-049 does for a setting the hooks
  cannot apply.
- During a run, `orchestrator-scope` denies any write to
  `.claude/spec-flow.config.json`, attributed or not: no agent's job writes
  it, and the person changes it between runs.

**Refused.**

- Leaving the implementer on the session's effort, as ADR-015 chose: the
  session's setting reaching an agent is what was ruled out.
- Refusing at the spawn when `CLAUDE_CODE_EFFORT_LEVEL` is set: mid-run it
  would stop every spawn (ADR-049).
- Freezing the routes into `.claude/state/` at the run's start: the session
  writes that directory, so the copy would be as open as the file.
- An effort variant of each agent file: it forks the prompts (ADR-015).
