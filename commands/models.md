---
description: Show which model tier and effort each spec-flow agent will run on in this repo, and which layer decided it. Optionally set or clear one agent's route.
argument-hint: "[<agent> <tier> | <agent> effort <level> | <agent> default]"
---

Run:

```
${CLAUDE_PLUGIN_ROOT}/bin/spec-flow models
```

Show its output to the human as it came out. **Do not re-derive any of it.** The
whole point of that report is that three layers decide an agent's model and no
single file shows more than one of them — the tier its frontmatter ships, the
project's override in `.claude/spec-flow.config.json`, and what
`ANTHROPIC_DEFAULT_<TIER>_MODEL` pins that tier to. Reading one and concluding
is how you get a confident wrong answer, which is the thing the report exists
to prevent. If it exits non-zero, `.claude/spec-flow.config.json` holds a
setting the hooks cannot apply; relay what it says and stop.

## With arguments

**$ARGUMENTS** is empty for the report above. Otherwise it is `<agent> <tier>`,
`<agent> effort <level>` or `<agent> default`, and you edit
`.claude/spec-flow.config.json` in the consuming repo:

- `<agent> <tier>` — set the agent's tier. An entry that is a tier string
  becomes that tier; an entry that is an object gets its `"model"` set.
- `<agent> effort <level>` — set the agent's effort, one of `low`, `medium`,
  `high`, `xhigh`, `max`. The entry becomes an object holding `"effort"`, with
  `"model"` kept if it named a tier.
- `<agent> default` — delete that agent's entry, falling back to what the
  plugin ships. Delete the `agents` object too if it ends up empty, rather than
  leaving `{}` behind.

Create the file, or the `agents` object, if either is missing; leave every
other key alone, `max_opus_calls` and `max_architect_calls` included. During a
run a hook denies the write: the routes are set between runs (ADR-060). Say
so, and that the person can stand the run down to change one.

Then run the report again and show what it says. That second run is the
confirmation — it reads the file back through the same code the spawn hook
uses, so "I wrote it" and "it applies" are the same statement rather than two.

Expect the edit to ask the human for approval: `.claude/` is a protected
directory, and a write there prompts even when file edits are otherwise
accepted. That is the harness, not a misconfiguration — say so rather than
looking for a way around it, and never reach for a permission bypass to
land a preference. In a non-interactive session where no one can approve,
report the exact change you would have made and stop.

Do not guess an agent name or a tier. The report lists every valid agent, and a
tier is one of `opus`, `sonnet`, `haiku`, `fable`. A **model id is never valid
here** — a spawn accepts only a tier, and pinning a concrete version is Claude
Code's own `ANTHROPIC_DEFAULT_<TIER>_MODEL` setting, per session rather than
per agent. If the human asks for a version, say that and offer the settings
entry instead of writing something this contract will refuse.
