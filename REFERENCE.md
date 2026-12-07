# Reference

Look-up material. For what spec-flow is and how to install it, see the
[README](README.md). The reasoning behind each rule is in
[`decisions/`](decisions/README.md).

- [The contract](#the-contract) — every field of `.spec-flow/config.json`
- [Four rules the contract cannot express](#four-rules-the-contract-cannot-express)
- [The base branch](#the-base-branch)
- [The second config file](#the-second-config-file)
- [Staying current](#staying-current)
- [Project skills](#project-skills)
- [Commands and agents](#commands-and-agents)
- [CLI](#cli)
- [Hooks](#hooks)
- [The live view](#the-live-view)
- [Phases](#phases)
- [`.claude/state/`](#claudestate)
- [What an install costs](#what-an-install-costs)
- [How a run unfolds](#how-a-run-unfolds) — the three flowcharts

---

## The contract

Everything the engine knows about your repo, at `.spec-flow/config.json` in
the repository root. Missing or malformed stops the run with a message naming
what to add; nothing guesses a runner or a directory. `spec-flow init`
generates it and reports what it could not determine. Opened at a subdirectory
of the repository, or at a directory in no repository — a workspace holding
several — `init`, `preflight`, the gate (`fail:root` in its history) and
`spec-flow check` refuse, and `phase-guard` refuses the phase write that would
start a run: git spells committed changes from the root, so from a subdirectory every
one would fall out of scope
([ADR-027](decisions/027-the-unit-of-a-run-is-the-repository.md),
[ADR-028](decisions/028-a-run-that-cannot-run-here-does-not-start.md)). To see
the contract as the engine reads it:

```bash
<plugin-or-clone>/bin/spec-flow config
```

A run does not freeze it. A change to `.spec-flow/`, or to a script or config
it runs through, made during a run changes what the gate judges with, and only
the diff shows it
([ADR-046](decisions/046-the-contract-is-not-frozen-during-a-run.md)).

### `verify`

| key | required | what it is |
|---|---|---|
| `scope_globs` | yes | Which files count as in scope, e.g. `["*.ts"]`. **git pathspecs**: `*` already crosses `/`, so `"*.ts"` covers every depth. `**` is refused — `"**/*.ts"` would drop the repo root |
| `lint` | yes | argv that lints, autofix on. Changed file paths are appended |
| `lint_no_fix` | yes | Same, report only (`spec-flow check --no-fix`) |
| `test` | yes | argv that runs the whole suite, with **no** extra arguments |
| `test_name` | yes | Names the runner in log sections, e.g. `"vitest"` |
| `lint_name` | yes | Names the linter in log sections |
| `lint_config_hint` | yes | Where your lint rules live, quoted back when a rule fires |
| `base_ref` | no | The ref this branch is judged against. Omit to auto-resolve |

A pattern that matches nothing the repo tracks blocks the gate as `fail:scope`,
since lint could then never run.

### `trace`

| key | required | what it is |
|---|---|---|
| `specs_dir` | no | Where capability specs live. Default `specs` |
| `report` | no | `{format, path}` of the report your suite writes; `format` is `junit` or `tap` |
| `executed_tests` | no | argv printing the tests that RAN, one per line. The alternative to `report` |
| `proof_dir` | yes | Where a new test goes, e.g. `test` — guidance for the agents, not what counts as proof |
| `proof_suffix` | yes | What a test file is called, e.g. `.test.ts` |
| `not_a_capability` | no | Files under `specs_dir` that are not specs. Default `["README.md", "glossary.md"]` |
| `require_skills_field` | no | Fail a live milestone with no `Skills:` field. Default `false` |

#### What makes a requirement proven

A requirement is proven when a test **that ran** reports a name containing its
id. Declare one source, not both.

- **`report`** (the default): add your runner's reporter flag to `verify.test`
  and name the file. The engine parses JUnit XML and TAP itself —
  `<skipped/>`, `# SKIP` and `# TODO` say a test did not count, whoever wrote
  the file ([ADR-005](decisions/005-a-report-format-is-not-a-runner.md)). `init`
  proposes the flag for the Node runners it knows
  ([ADR-007](decisions/007-the-supported-scope-is-node.md)). The gate and
  `spec-flow check` remove the previous report before each suite, so a suite
  that stops writing it is refused, never judged by the last run's file.
- **`executed_tests`** (the escape hatch, for a runner with no standard
  report): `spec-flow init --translator` scaffolds
  `.spec-flow/tests-that-ran.mjs` with one marked hole; it exits non-zero until
  filled and is never overwritten.

Rules either way:

- **Names carry the id.** `describe > REQ-USER-001_rejects` and
  `test_REQ_USER_001_rejects` both bind (`_` is read as `-`); `REQ-USER-0011`
  never reads as `REQ-USER-001`.
- **A test that did not run is not proof.** `it.skip`, `test.todo`,
  `describe.skip`, a `--grep` that leaves it out and a runtime `t.skip()` all
  end absent from the report.
- **The body is not checked.** A test with the id and no assertion passes the
  gate; the engine reads no source
  ([ADR-020](decisions/020-a-tagged-test-is-judged-not-measured.md)).
  `MODE=FOLD` reads each new requirement's test once per change and reports weak
  ones on its `GAPS:` line, without gating.
- **Nothing to prove, nothing checked.** With no source declared, or a report
  not written yet, `spec-trace` says so and passes — until a requirement
  exists, when an unreadable source is refused.
- **An empty `specs_dir` passes until the first `SHIPPED` change** that names a
  requirement; after that it fails, because the fold claimed its deltas landed
  there.

`spec-trace` separates a report never written, a report holding nothing, a
report whose every case was skipped, and a requirement with no test. Run
`spec-flow check`, which runs your suite first; `spec-flow trace` alone reads
whatever the last run left.

### Writing a capability spec

`init` writes these rules into `specs/README.md`:

```markdown
<!-- spec-scope: modules/user -->

# User

### REQ-USER-001 — the user can reset their password by email

The system sends a single-use link, valid for one hour.
```

- The id prefix comes from the filename: `specs/user-profile.md` declares
  `REQ-USER-PROFILE-`.
- Exactly three digits. Ids are permanent — never renumbered or reused.
- The scope marker is required. Requirements are `###` headings, id first; a
  heading shaped like one and not read as one (`### REQ-USER-10`) fails on the
  branch that writes it. One the base branch already has is said, not failed.

### Declaring a delta

A change spec declares what it does to `specs/`. `ADDED` fails when the new id
has no test that ran; `REMOVED` fails when a test still reports an id no spec
declares. Once a change of this branch is stamped SHIPPED, an `ADDED` id it
never wrote into `specs/` fails unless a change `REMOVED` it, and so does a
`REMOVED` id still there; during a run, from its fold on. Each archived change
has a folder of its own: one folded inside another, or beside one a case apart,
fails ([ADR-048](decisions/048-a-shipped-changes-deltas-are-held-to-specs.md)).

A delta is one line under `## Requirement deltas`, `- VERB REQ-<CAP>-0NN —
<text>`: `ADDED`, `CHANGED` or `REMOVED` in capitals, and one id. Every other
line of the section names only ids a delta line reads; a delta's own text, and
`- none`'s, may name any id, but not after a verb in capitals; the text starts
at ` — `, a colon, a parenthesis, or a dash before a word. A line naming
another id — a table row, a heading, a note, a delta spelled another way — a
second id or number before a delta's text, an id spelled another way
(`REQ-USER-10`), a line led by `ADDED`, `CHANGED` or `REMOVED` that is no
delta, deltas under another heading, and a section with neither a delta nor a
`none` line are refused when the spec leaves `spec`, and in a SHIPPED change of
this branch that names an id; never at a milestone gate. Code, and an HTML
comment that starts a line, are not read. A claim that appears, disappears or
changes is `REMOVED` + `ADDED` on a new id.
`CHANGED` is only for edits that move no proof, and names which
([ADR-009](decisions/009-a-changed-delta-says-which-kind-it-is.md)):

```markdown
- CHANGED REQ-USER-001 (wording)    — means what it meant; the text is clearer
- CHANGED REQ-USER-001 (correction) — was wrong; now matches behaviour that
                                      already exists and is already proven
```

`(correction)` is legal only in a `/spec-fix` brief (case 3).

An `ADDED` that pairs a prohibition with another claim, such as "filters by A
and B, never by C", fails: a test of what it allows would prove it. What it
forbids takes an id of its own
([ADR-045](decisions/045-a-prohibition-has-an-id-of-its-own.md)).

### `extra_checks`

Your own checks, run at every gate and again at `done`.

| key | required | what it is |
|---|---|---|
| `name` | yes | Shown in gate output |
| `cmd` | yes | argv, e.g. `["node", "scripts/my-check.mjs"]` |
| `field` | yes | The key it writes in `gate-history.log` |
| `green` | no | Line printed when it passes |
| `hint` | no | Appended to the block message when it fails |
| `class` | no | `"lint/trace"` (route as an edit, default) or `"behaviour"` (route as a re-plan) |

A `cmd` naming a repo-local script that does not exist yet is skipped, not
failed; one naming a file under `node_modules/` that is not installed fails.
`init` offers the repo's `build` and `typecheck` scripts as entries.

### `unscoped_denied`

What is redirected when an agent runs the whole suite mid-milestone. A
consistency guard for context size, not a security boundary.

| key | what it is |
|---|---|
| `scripts` | Package scripts denied while implementing, e.g. `["test", "lint"]` |
| `tools` | Binaries denied directly, e.g. `["vitest", "eslint"]` |
| `scoped_allowed` | Scripts that stay allowed, e.g. `["check"]` |
| `scoped_alternative` | What to run instead, quoted in the denial |
| `scoped_examples` | Concrete allowed invocations, shown in the denial |

---

## Four rules the contract cannot express

- **Gitignore `.claude/state/`.** Tracked, the tree is never clean and the gate
  skips every run after the first. A *committed* `phase` reads as no phase at
  all, so a cloned repo cannot arm the engine
  ([ADR-017](decisions/017-a-repository-does-not-get-to-arm-this-engine.md)).
- **No `--passWithNoTests`** (or equivalent) in `verify.test`: it turns a run
  that matched nothing into a green one.
- **`verify.test` finishes inside 1800s.** A Stop hook that times out is
  cancelled, and a cancelled Stop hook allows the stop. The gate writes
  `result=running` first, so the next gate finds the survivor, records
  `fail:killed` and blocks once. Declare a smoke subset if your suite is slower
  ([ADR-008](decisions/008-the-suite-is-never-scoped-to-the-diff.md)).
- **Work on a branch off your base.** Scope is the diff against the base; work
  committed onto the base branch has an empty diff, so the gate blocks as
  `fail:base` rather than let lint sit out the run.

---

## The base branch

Resolved in order: `verify.base_ref`, `refs/remotes/origin/HEAD`, then
`origin/main`, `main`, `origin/master`, `master`, `origin/develop`, `develop`,
`origin/trunk`, `trunk`.

None resolves → `preflight` refuses the run, the gate blocks one already
underway, and `spec-trace` fails over an archived change it cannot tell as
this branch's or inherited, so `spec-flow trace` in CI needs the base once a
change is SHIPPED with an id. Resolves to **HEAD itself** → only the gate
blocks (a fresh feature branch sits at its base until its first commit, so
`preflight` cannot tell), and `spec-trace` reads every archived change as
inherited.
There is no fallback: comparing HEAD with itself is indistinguishable from
"nothing changed". Declare `base_ref` for a release branch or a fork. A shallow
or single-branch clone holds no base, declared or not: check out with
`fetch-depth: 0`, or run `git fetch origin '+refs/heads/*:refs/remotes/origin/*'`,
with `--unshallow` in a shallow clone. Both refusals write `fail:base`;
`files=-` means the base could not be named, `files=0` means it resolved to
HEAD.

---

## The second config file

`.claude/spec-flow.config.json` — preferences, not facts about the repo:

```json
{ "max_opus_calls": 6, "max_architect_calls": 3, "agents": { "architect": "fable" } }
```

- **`max_opus_calls`** (default 6) caps planner calls per run, and
  **`max_architect_calls`** (default 3) caps architect calls, each by role,
  whatever tier it runs on. Past a cap the spawn is denied and the
  orchestrator summarises for a human. Counters: `.claude/state/opus_calls`
  and `.claude/state/architect_calls`
  ([ADR-038](decisions/038-the-architect-answers-the-implementer-and-a-re-plan-needs-a-wrong-plan.md)).
- **`agents`** routes an agent: a tier (`opus`, `sonnet`, `haiku` or
  `fable`), or `{ "model": <tier>, "effort": <level> }` with either key. The
  architect advisor runs on Opus unless routed;
  `/spec-flow:models architect fable` moves it to Fable. A hook writes the
  route, or the agent's own frontmatter, into every spawn, over whatever the
  orchestrator asked for; an unknown agent, tier or level denies the spawn
  ([ADR-014](decisions/014-a-project-routes-tiers-not-versions.md),
  [ADR-058](decisions/058-an-agents-model-and-effort-are-routed-never-inherited.md)).
- **Effort is never the session's.** Every agent declares one
  ([ADR-015](decisions/015-effort-is-declared-where-the-role-is-emphatic.md));
  a route changes it. `CLAUDE_CODE_EFFORT_LEVEL` would override them all and no hook
  can write over it, so a run does not start while it is set.
- **During a run** nothing that goes through the hooks writes this file: the
  routes and caps are the person's, set between runs.
- **A concrete model version** is session-wide, set in the project's
  `.claude/settings.json` as `{"env": {"ANTHROPIC_DEFAULT_OPUS_MODEL": "<id>"}}`
  ([ADR-013](decisions/013-an-agent-names-a-tier-not-a-version.md)).
- **A run does not start** over a file that does not parse or is not a JSON
  object, a cap that is not a whole number of calls (`null` included), or a
  route to an unknown agent or tier
  ([ADR-049](decisions/049-a-setting-the-hooks-cannot-apply-refuses-a-runs-start.md)),
  or with `CLAUDE_CODE_EFFORT_LEVEL` set. Mid-run each hook applies what it can: a file that does not parse gives the
  defaults, which the live view says; a cap no count can reach denies that
  role's calls; a route that cannot be applied denies this plugin's spawns.

`spec-flow models` prints what each agent will run on and which layer decided
it, through the same code the spawn hook uses. None of this resets between
conversations; `/model` and a session's effort change the orchestrator alone.

---

## Versions

- **Claude Code** — recorded, not checked: `cc=` on every gate-history line
  ([ADR-004](decisions/004-versions-checked-versus-recorded.md)), read from the
  session's transcript ([ADR-041](decisions/041-claude-code-is-read-from-the-transcript.md)).
- **The engine** — `engine=` on the same line: the commit of the copy that
  judged, or `v<version>` when no commit resolves
  ([ADR-018](decisions/018-the-engine-records-a-revision-not-a-version.md)).

## Staying current

Neither `plugin.json` nor the marketplace entry declares a `version`, so Claude
Code falls through to the git SHA and every push to `main` is an update
([ADR-003](decisions/003-no-plugin-version-field.md)). Take it with
`claude plugin update spec-flow@spec-flow-marketplace`, or `/plugin` →
**Installed** → **Update now**; a session keeps what it loaded until
`/reload-plugins` or the next launch. `claude plugin marketplace update` without
a name refreshes the listing and leaves the installed plugin where it is.
An update reaches a run in flight: a check added since can fail its next gate
or its fold.

Background auto-update is off by default for third-party marketplaces. Once on,
it runs once per interactive session, within ten minutes of the first message,
and the session then says to `/reload-plugins`. `DISABLE_AUTOUPDATER`,
`DISABLE_UPDATES` or `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` turns it off
unless `FORCE_AUTOUPDATE_PLUGINS=1`. Turn it on per install under `/plugin` →
**Marketplaces**, or for a repo in its `.claude/settings.json`:

```json
{
  "extraKnownMarketplaces": {
    "spec-flow-marketplace": {
      "source": { "source": "github", "repo": "IgnacioMarin402/spec-flow-plugin" },
      "autoUpdate": true
    }
  }
}
```

That entry wins over the per-install toggle, needs this folder trusted (not a
parent), registers the marketplace without installing the plugin, and is
replaced whole by a higher-precedence file defining the same name. A headless
`claude -p` session never uses it.

A clone run from a terminal or CI does not follow: it moves when you pull it.

---

## Project skills

Claude Code already lists every skill's name and description to the agents, and
this plugin adds no index. The agents ship with no `skills:` frontmatter — which
skills exist is your codebase's business — and `planner` and `implementer`
carry the `Skill` tool.

The routing happens at plan time: each `milestones/Mk.md` has a `Skills:` field
the planner fills (`none` when nothing applies), and the implementer loads what
it names **before its first edit**. The reviewer checks the field;
`spec-trace` fails a missing one only with `trace.require_skills_field: true`,
which cannot be inferred because skills also arrive from plugins and from
`~/.claude/skills/`.

To preload instead, add your own `.claude/agents/implementer.md` with a
`skills:` line: a project agent outranks a plugin's.

**Write one skill that says how a module is built here** — its layers, the
kinds of file each has, how each is named, what a test is called — and keep it
under a page. The planner loads it before it opens any code and names it in
every milestone that adds a file, so the implementer loads it before its first
edit. Without it each agent learns the same thing from the source, in every
run, in its own cold context: on the run that prompted this, a planner with no
such statement read 25 files of two modules the change did not touch.
`spec-flow stats` reports each phase's reads outside the change's scope, which
is how you tell the statement is missing or incomplete
([ADR-026](decisions/026-anatomy-is-stated-not-learned-from-source.md)). A
short statement fits in `CLAUDE.md` instead, which every agent already
carries. Few skills with short descriptions beat many: every skill's name and
description is listed in every turn of the agents that carry the `Skill` tool.

---

## Commands and agents

| | |
|---|---|
| `/spec-flow <requirement>` | Full pipeline: spec, plan, review, implement, fold |
| `/spec-fix <what's broken>` | Defect flow: triage, one implementer pass, same gate |
| `/spec-flow:models` | Which tier and effort each agent runs on and who decided. `<agent> <tier>` or `<agent> effort <level>` sets one, `<agent> default` clears it |
| `/spec-flow:resume [<SLUG>]` | Picks up a run a dead session left, at the step the disk says it reached ([ADR-024](decisions/024-a-run-resumes-from-what-is-on-disk.md)) |
| agents | `spec-writer`, `planner`, `reviewer`, `implementer`, `architect` — each one's tier and effort are in its own frontmatter; `spec-flow models` prints them |

---

## CLI

| command | what it does |
|---|---|
| `spec-flow init` | Generate `.spec-flow/config.json` and scaffold. `--force` to overwrite |
| `spec-flow check` | Lint changed files + full suite + unscoped checks. `--no-fix` to report only |
| `spec-flow config` | The contract as the hooks read it, or why it does not load |
| `spec-flow trace` | `spec-trace` alone |
| `spec-flow stats` | Report over live and archived telemetry. `--raw` dumps the timeline |
| `spec-flow status` | Where the live run is, what the gate last said, what it has cost |
| `spec-flow resume [<SLUG>]` | The step an unfinished run resumes at, and the evidence for it |
| `spec-flow models` | Which tier each agent runs on here, and which layer decided it |
| `spec-flow telemetry --mark` | Record the telemetry offset at the start of a run |
| `spec-flow telemetry <SLUG>` | Archive this run's slice into the change folder |

**Inside a session none of this is needed**: every hook, command and agent
resolves through `${CLAUDE_PLUGIN_ROOT}`. The CLI is for a terminal without
Claude Code and for CI.

It is `<clone>/bin/spec-flow`, run from your repo's root: a clone of this
repository, pinned to a commit or a tag, carries the binary for every platform
and needs nothing installed
([ADR-051](decisions/051-the-engine-is-one-binary-per-platform-committed-with-its-source.md)).
In CI:

```bash
git clone --depth 1 https://github.com/IgnacioMarin402/spec-flow-plugin .spec-flow-engine
.spec-flow-engine/bin/spec-flow check
```

`<clone>` can be the installed plugin's own directory — the copy the gate runs.
Put `<clone>/bin` on `PATH` for the short `spec-flow`, which the `check` script
`init` adds to `package.json` runs. On Windows `bin/spec-flow` runs from Git
Bash; from PowerShell or `cmd`, run `<clone>/bin/windows-amd64/spec-flow.exe`,
and put `<clone>/bin/windows-amd64` on `PATH` for the short name. Nothing is published to a registry, and
`spec-flow` on npm is an unrelated package.

---

## Hooks

| hook | event | fires on | what it does |
|---|---|---|---|
| `session-start` | `SessionStart` | — | Resets a run phase untouched for 6h+ to `idle` |
| `human-turn` | `UserPromptSubmit`, `Stop`, `PostToolUse` | `AskUserQuestion` (`PostToolUse`) | Records when the session's turn ends and when a person answers — never what they said — for the case 3 check ([ADR-036](decisions/036-a-case-3-waits-for-a-persons-answer.md)). Enforces nothing |
| `preflight` | `PreToolUse` | `Task`, `Agent`, `SendMessage` | Refuses a run whose project directory is not the repository root, whose contract does not load, whose base does not resolve, or that has a live change folder the base already has |
| `no-gate-cmds` | `PreToolUse` | `Bash` | Denies whole-repo lint/test runs while implementing |
| `phase-guard` | `PreToolUse` | `Bash`, `Write`, `Edit` | Denies a phase outside the closed set, an unearned `done` or `idle`, a `blocked` the gate did not write, the phase write that would start a run where the engine cannot run or over a setting in `.claude/spec-flow.config.json` the hooks cannot apply, and leaving `spec` while a live spec is not ready to build from, or a case 3 brief has no person's answer since it was written |
| `orchestrator-scope` | `PreToolUse` | `Read`, `Write`, `Edit`, `MultiEdit`, `NotebookEdit`, `Bash` | During a run, denies the session itself — not a subagent — reading a repository file outside `specflow/`, `specs/`, `.spec-flow/`, `.claude/` and the root's `*.md`, or writing, moving or deleting one outside `.claude/state/` and `specflow/`, or a log under `.claude/state/` ([ADR-034](decisions/034-the-orchestrator-routes-and-a-hook-keeps-it-routing.md)) |
| `opus-budget` | `PreToolUse` | `Task`, `Agent`, `SendMessage` | Counts planner and architect calls, each against its own cap, and denies past it |
| `arm-gate` | `PreToolUse` | `Task`, `Agent`, `SendMessage` | Writes `implement` when the implementer is engaged without it, by type, name or a message to its id; from `spec`, denies the spawn instead while a live spec is not ready to build from; in any run phase, denies it while a case 3 brief has no person's answer since it was written; on `done` or `idle`, denies this flow's implementer, which works only inside a run ([ADR-044](decisions/044-the-implementer-works-only-inside-a-run.md)) |
| `dispatch-guard` | `PreToolUse` | `Task`, `Agent`, `SendMessage` | Records, and lets through, a dispatch of the session's the commands do not describe: an agent outside its phase, one that is not this flow's, an implementer handed more or less than `plan.md` and its milestone, a message to an agent this session did not spawn ([ADR-035](decisions/035-a-dispatch-is-recorded-before-it-is-denied.md)); outside a run, this flow's agent put to work at all ([ADR-040](decisions/040-a-flow-agent-put-to-work-outside-a-run-is-recorded.md)) |
| `model-route` | `PreToolUse` | `Task`, `Agent` | Runs every spawn of this plugin in the background (interactive sessions), and applies the project's `agents` routing to it |
| `stale-resume` | `PreToolUse` | `SendMessage` | Denies resuming one of this plugin's agents whose prompt cache has expired ([ADR-025](decisions/025-an-agent-is-resumed-only-while-its-cache-is-warm.md)) |
| `lint-on-write` | `PostToolUse` | `Write`, `Edit` | Lints the file just written |
| `register-agent` | `PostToolUse` | `Task`, `Agent` | Maps session ids to agent types, so a `SendMessage` can be charged |
| `run-trace` | `PostToolUse`, `PostToolUseFailure`, `SubagentStop` | `Write`, `Edit`, `Read`, `Bash` (a failure: `Bash`) | The run's timeline, and each subagent's return. Enforces nothing; answers a test run whose file did not load with how to make it a red run ([ADR-053](decisions/053-a-red-run-is-a-test-the-runner-reports-failed.md)) |
| `agent-gate` | `SubagentStop` | — | Sends back, at most twice per agent, a return the orchestrator cannot route — no `STATUS:` where a return is owed, a status the agent's contract does not declare, a `*_PATH` to nothing — and a spec-writer's that breaks [ADR-030](decisions/030-a-spec-states-what-it-assumed-and-asks-at-most-three.md) ([ADR-031](decisions/031-an-agents-return-is-checked-before-it-is-acted-on.md)) |
| `token-trace` | `Stop` | — | Token accounting from the session's and its subagents' transcripts, an advisor's consultations apart, charged to whoever consulted it. Enforces nothing |
| `gate` | `Stop` | — | The external gate. The only hook that fails closed |

`gate`, `lint-on-write` and `no-gate-cmds` arm only on `implement`.
`preflight`, `opus-budget`, `stale-resume`, `phase-guard`, `orchestrator-scope` and `agent-gate` stand down
outside a run; `dispatch-guard` records only this flow's agents there, and `arm-gate` denies only its implementer. `model-route` applies to every spawn of this plugin's agents. Every hook but the gate
fails open on its own crash.

What the agent gate can see is a return's shape, the files on disk, the ids in
`specs/`, and which files the agent opened with Read. It cannot see an
ambiguity the spec-writer resolved without asking and did not list, a delta no
test could prove, or a contradiction with `specs/` nobody declared. Those stay
with the human at sign-off and with the reviewer.

---

## The live view

A mod in the same `hooks.json`
([ADR-037](decisions/037-a-mod-may-show-the-sessions-events-and-still-decides-nothing.md)).
It shows a pane with one box per spec-flow agent while the agent works: model,
effort, time, requests, how many tools and skills it called, the advisor's
consultations and their time, its tokens split into cache read, fresh and
output, and the last tool. When the agent finishes, its box shows the
`STATUS:` it handed back, and a box the agent gate sent back says how often
and why. Above the boxes sit the orchestrator, the phase, the last gate with the
checks it failed, the planner's and the architect's calls against their caps,
and any check whose own log says it stood down during this run
([ADR-047](decisions/047-an-observer-stays-a-command-hook-and-the-live-view-shows-its-record.md)).
The run line totals them with what the session cost as `/cost` counts it, and
the status line names the phase and who is running.

- `/spec-flow-live` opens the pane, even mid-turn. The pane also opens by
  itself at the first spawn, if there is room beside the transcript.
- It shows this session's run only: a phase another session owns, or one git
  tracks, shows as none.
- It gates nothing. The numbers `status`, `stats` and the snapshot report are
  `token-trace`'s, the advisor's tokens among them: Claude Code's events do
  not carry those, so the pane counts consultations only.
- The plugin's `live_view` setting turns it off. A Claude Code without
  function hooks skips it, and the engine runs as before.

---

## Phases

`.claude/state/phase` is the spine: every hook reads it to decide whether it is
armed.

| phase | written by | arms |
|---|---|---|
| `spec`, `plan`, `review` | orchestrator | `preflight`, Opus budget, `phase-guard`, `arm-gate`, `dispatch-guard` |
| `implement` | orchestrator, or `arm-gate` if it forgot | **the gate**, **lint-on-write**, **the command deny**, plus the above |
| `blocked` | **the gate**, at the attempt cap | `preflight`, Opus budget, `phase-guard`, `arm-gate`, `dispatch-guard` |
| `done` | orchestrator, if `phase-guard` allows | `dispatch-guard`, for this flow's agents only; `arm-gate`, denying its implementer |
| `idle` | orchestrator on rejection; `session-start` on an abandoned run | `dispatch-guard`, for this flow's agents only; `arm-gate`, denying its implementer |

- **The vocabulary is closed.** Any other value would disarm every hook at
  once, so `phase-guard` denies it.
- **The turn that writes `done` is the run's last**
  ([ADR-043](decisions/043-the-turn-that-writes-done-is-the-runs-last.md)):
  `run-trace` records the call that wrote it, and `token-trace` charges that
  turn.
- **A run that cannot run here does not start**
  ([ADR-028](decisions/028-a-run-that-cannot-run-here-does-not-start.md)). The
  first run phase written while no run is in progress is denied unless the
  directory is a repository root, the contract loads, the base resolves, no
  live change folder is one the base already has
  ([ADR-032](decisions/032-a-change-the-base-already-has-is-not-this-runs.md))
  and every setting in `.claude/spec-flow.config.json` can be applied
  ([ADR-049](decisions/049-a-setting-the-hooks-cannot-apply-refuses-a-runs-start.md));
  nothing is armed by a refused start. A start phase-guard cannot read is met
  by `preflight` at the first spawn, which checks all of it but the settings.
- **A phase write leaving `spec` needs a spec its first gate would accept**
  ([ADR-030](decisions/030-a-spec-states-what-it-assumed-and-asks-at-most-three.md)).
  `plan`, `review` or `implement` written from `spec` is denied while a live
  spec with no plan yet has no `## Assumptions` (a `/spec-fix` brief needs
  none), writes a delta no check reads, has the name of an archived change in
  any case — its fold would land inside that change — or fails a check
  spec-trace makes of live changes. `arm-gate` holds the implementer spawn
  that would leave `spec` to the same check
  ([ADR-035](decisions/035-a-dispatch-is-recorded-before-it-is-denied.md)).
- **A case 3 waits for a person's answer**
  ([ADR-036](decisions/036-a-case-3-waits-for-a-persons-answer.md)). While a
  live fix brief carries a `CHANGED … (correction)` delta that no person has
  answered since its last write — a prompt typed after the session's turn
  ended, or an answered question — leaving `spec` and engaging the implementer
  are denied. It stands down, and says so in `human-turn-unmatched.log`, where
  no answer was ever recorded.
- **A run does not end itself without a verdict**
  ([ADR-022](decisions/022-a-run-does-not-end-itself-without-a-verdict.md)).
  `done` needs every unscoped check green, no unarchived `specflow/<SLUG>/`,
  and a gate pass on the current commit. `idle` is denied from `implement`, and
  from `spec`/`plan`/`review` until the change is stamped and archived; from
  `blocked` it is allowed. `blocked` is written only by the gate.
- **A phase belongs to one session.** `phase-guard` records the writer in
  `.claude/state/phase.session`; the gate and the Opus budget ignore a phase
  sealed by another session. Both checks fail closed
  ([ADR-017](decisions/017-a-repository-does-not-get-to-arm-this-engine.md)).
- **To stand a run down yourself**: `printf 'idle' > .claude/state/phase`.
- **Without a terminal** (`claude -p`, the Agent SDK, CI) a run needs
  `--permission-mode auto` or `bypassPermissions`. `.claude/` is a protected
  path: in `default` and `acceptEdits` the phase write asks a human who is not
  there, no allow rule pre-approves it, and the run never starts. The command
  is `/spec-flow:spec-flow` (or `/spec-flow:spec-fix`): there the short name
  is no command, reaches the session as text, and `human-turn` tells it so.

---

## `.claude/state/`

Gitignored working files; delete one to reset that piece of state.

| file | what it holds |
|---|---|
| `phase` / `phase.session` | The current phase, and the session that owns it |
| `gate_attempts` | Consecutive gate failures. Reset on pass, capped at 5 |
| `current-milestone` | `<SLUG> <Mk> [<implementer session>]`, written at each implementer spawn whose prompt names `specflow/<SLUG>/milestones/<Mk>.md`, the session when the spawn names one; where `resume` positions the run |
| `opus_calls` / `architect_calls` | Planner calls / architect calls this run |
| `gate-history.log` | One line per gate invocation; a surviving `running` line means that invocation was killed |
| `gate-failure.log` / `.full.log` | Last failure, truncated for the planner / whole for a human |
| `run-trace.log` | Reads, writes, test verdicts, subagent outcomes, agent-gate checks, token counts, the write that closed the run |
| `run-offset` / `token-offset` | Where this run's telemetry starts / how far the token accounting has read |
| `agent-registry` | Session id → agent type |
| `model-routes.log` | One line per re-routed agent |
| `human-turn.log` | One line per turn end, prompt (by source) or answered question — never what was said. The case 3 check reads it |
| `*-unmatched.log` | What each hook could not read — how a hook that fails open reports its blind spots |

---

## What an install costs

`claude plugin details spec-flow` prints what the plugin adds to every session
and what each agent and command costs when invoked. The hooks cost no model
context — the checks run outside the model.

---

## How a run unfolds

Nothing coordinates a run but `.claude/state/phase`. A subagent finishes, the
orchestrator's turn ends, and the `Stop` hook runs the checks outside the model
and either allows the stop or blocks with the next instruction. The
orchestrator never writes code; the gate's block message *is* the next step.

### `/spec-flow` — a feature

```mermaid
flowchart TD
    A(["/spec-flow &lt;requirement&gt;"]) --> B["SPEC — spec-writer <br/> writes spec.md and proposal.md"]
    B -->|"NEEDS_INPUT"| Q{{"HITL 1 — open questions, <br/> asked in the chat"}}
    Q -->|"answers"| B
    B -->|"SPEC_READY"| S{{"HITL 2 — sign-off on the <br/> deltas and the decision"}}
    S -->|"no"| REJ["stamp REJECTED, archive the folder, <br/> phase idle — the record is the deliverable"]
    S -->|"yes"| P["PLAN — planner <br/> plan.md plus one file per milestone"]
    P --> R["REVIEW — reviewer <br/> reads the spec and every milestone file"]
    R -->|"ESCALATE"| CON["planner, MODE=CONSULT"]
    CON --> R
    R -->|"CHANGES_REQUESTED"| P
    R -->|"APPROVED"| I["IMPLEMENT Mk — implementer <br/> one fresh session per milestone"]
    I -->|"NEEDS_ARCHITECT"| ARCH["architect"]
    ARCH --> I
    I -->|"BLOCKED"| RE["planner, MODE=REPLAN"]
    RE --> I
    I -->|"IMPLEMENTED"| CM["orchestrator commits and pushes, <br/> then ends its turn"]
    CM --> G{{"THE GATE — Stop hook, outside the model"}}
    G -->|"lint or trace, attempts 1-2 <br/> a red test, attempt 1"| I
    G -->|"whatever survives that"| RE
    G -->|"5 failures"| BLK["phase blocked — a human decides"]
    G -->|"green, first report for this commit — <br/> blocks and wakes the orchestrator"| MORE{"another milestone?"}
    MORE -->|"yes, Mk+1"| I
    MORE -->|"no"| F["FOLD — spec-writer <br/> verify the deltas landed, <br/> read each new test for what it asserts, <br/> stamp SHIPPED, archive"]
    F --> G2{{"the gate again, on the fold commit"}}
    G2 -->|"gap in the specs' wording"| F
    G2 -->|"gap in code or tests"| RE
    G2 -->|"green"| D["DONE — phase done, <br/> archive the telemetry, print the stats"]
```

A milestone gets a **fresh** implementer session; every retry within it goes
back to the *same* session, because re-reading from a cold context is where
most of a run's tokens go.

### `/spec-fix` — a defect

A defect is a closed question — which side is wrong, the code or its
requirement — so this flow triages instead of planning, and drops the planner
and the reviewer.

```mermaid
flowchart TD
    A(["/spec-fix &lt;what is broken&gt;"]) --> T["TRIAGE — spec-writer <br/> phase spec, gate disarmed"]
    T --> C1["case 1 — UNSPECIFIED <br/> nothing lied, there was no claim"]
    T --> C2["case 2 — WEAK-TEST <br/> the requirement is right, <br/> its test proved too little"]
    T --> C3["case 3 — WRONG-SPEC <br/> the code obeyed, the requirement was wrong"]
    T --> C4["case 4 — INFRA <br/> outside the contract's proof surface"]
    T --> C5["case 5 — NOT-A-FIX <br/> this changes behaviour: it is a feature"]
    C3 --> H{{"HITL — a human confirms the <br/> old requirement was actually wrong"}}
    C5 --> REJ["stamp REJECTED, archive, <br/> phase idle — it belongs to /spec-flow"]
    H -->|"confirmed"| W
    H -->|"it was right after all"| T
    C1 --> W
    C2 --> W
    C4 --> W
    W["WORK ORDER — written by the triage <br/> plan.md + milestones/M1.md; phase implement"]
    W --> I["FIX — implementer"]
    I --> CM["commit, push, end the turn"]
    CM --> G{{"the same GATE"}}
    G -->|"lint or trace, attempts 1-2 <br/> a red test, attempt 1"| I
    G -->|"whatever survives that"| T
    G -->|"5 failures"| BLK["phase blocked — a human decides"]
    G -->|"green"| F["FOLD — spec-writer <br/> stamp SHIPPED, archive"]
    F --> D["DONE"]
```

Only cases 3 and 5 stop for a human: a diff cannot tell a requirement rewritten
to match the code from one rewritten to match the bug.

### The gate

```mermaid
flowchart TD
    S(["Stop — the orchestrating turn ends"]) --> P{"phase is implement, <br/> untracked, and this session's?"}
    P -->|"no"| ALLOW["allow the stop, record nothing"]
    P -->|"yes"| ROOT{"project directory is <br/> the repository root?"}
    ROOT -->|"no"| BLK0["BLOCK — open Claude Code <br/> at the root (ADR-027)"]
    ROOT -->|"yes"| CFG{"contract readable?"}
    CFG -->|"no"| BLK1["BLOCK — a human fixes <br/> .spec-flow/config.json"]
    CFG -->|"yes"| DIRTY{"tree clean? <br/> ignoring .claude/state/"}
    DIRTY -->|"dirty"| JUDGED{"has any gate <br/> judged this commit?"}
    JUDGED -->|"no"| WAKE["skip-dirty, then BLOCK — <br/> nothing is coming to judge this commit <br/> (once per commit)"]
    JUDGED -->|"yes"| SKIP["skip-dirty, allow the stop — <br/> an implementer may still be writing <br/> (10 in a row wakes the run once)"]
    DIRTY -->|"clean"| SEEN{"has this commit's sha <br/> already passed?"}
    SEEN -->|"yes, repeat stop"| QUIET["allow the stop, one notice, <br/> nothing spawned"]
    SEEN -->|"no"| BASE{"base branch <br/> resolvable?"}
    BASE -->|"no"| BLK2["BLOCK — a human adds <br/> verify.base_ref to the contract"]
    BASE -->|"resolves to HEAD"| BLK2
    BASE -->|"yes"| SCOPE{"can scope_globs match <br/> anything this repo tracks?"}
    SCOPE -->|"no"| BLK3["BLOCK — a human fixes <br/> verify.scope_globs. <br/> lint could never run"]
    SCOPE -->|"yes"| RUN["lint over the changed files <br/> the FULL test suite, always <br/> THEN spec-trace and every extra_check"]
    RUN -->|"all green"| PASS["BLOCK — wake the orchestrator <br/> with what to do next. <br/> attempts reset to 0"]
    RUN -->|"red"| CLS{"which class, <br/> which attempt?"}
    CLS -->|"lint or trace, attempts 1-2"| FIX["back to the session whose edits <br/> are being judged: fix exactly these"]
    CLS -->|"a red test, attempt 1"| FIX
    CLS -->|"anything that survives that"| REPLAN["re-plan this milestone — <br/> in /spec-fix, re-triage instead"]
    CLS -->|"the 5th failure"| CAP["write phase blocked, <br/> hand it to a human"]
```

- **Nothing is judged while a subagent is still running** — the stop ends a
  turn, not a milestone ([ADR-023](decisions/023-every-spawn-runs-in-the-background.md)).
- **A dirty tree is not judged** — a background implementer may be mid-write —
  but it wakes the run once on a commit no gate has judged, and after ten
  dirty stops in a row ([ADR-012](decisions/012-a-dirty-tree-on-an-unjudged-commit-wakes-the-run.md)).
- **spec-trace runs after the suite**, so it judges this run's report.
- **Lint is scoped to the changed files; the suite never is**, not even on an
  empty scope ([ADR-008](decisions/008-the-suite-is-never-scoped-to-the-diff.md)).
- **A pass blocks once per commit**, not once per stop
  ([ADR-010](decisions/010-a-green-gate-wakes-the-run.md)).
- **The failure class decides the route**: a traceability gap is usually a test
  that never named its requirement — an edit, not a re-plan.
- **It fails closed**: an unhandled throw blocks, because a Stop hook that
  prints nothing allows the stop.
