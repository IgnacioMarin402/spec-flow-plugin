//! `model-route` — PreToolUse on a spawn — rewrites every spawn of this
//! plugin's agents: the tier and the effort it runs on, the project's route
//! or else the agent's own frontmatter (ADR-014, ADR-060), and
//! `run_in_background: true` in an attended session (ADR-023). Every spawn,
//! not only a re-routed one: a spawn's own `model` or `effort` is the
//! orchestrator's choice, and measured on 2.1.337 it applies unless a hook
//! writes over it. Both rewrites live here because each sibling hook is
//! handed the ORIGINAL input. No permissionDecision: a hook that picks a
//! model has no business answering that. Not gated on the phase: routing is
//! the project's standing answer.

use serde_json::{Value, json};

use crate::agents::{self, Source};
use crate::hooks::{Exit, Input};
use crate::payload::AgentCall;
use crate::state;

pub fn run(input: &Input) -> Exit {
    // A spawn this cannot read names no agent of this plugin's: untouched.
    let Ok(call) = input.read::<AgentCall>() else {
        return Exit::Pass;
    };
    let spawn = call.input();
    let shipped = agents::shipped_routing();
    if shipped.is_empty() {
        return Exit::Pass;
    }
    let names: Vec<&String> = shipped.keys().collect();
    let agent = agents::match_agent(&agents::nameish_fields(&spawn), &names);
    if agent.is_empty() {
        return Exit::Pass; // another plugin's agent, or the harness's
    }
    let root = state::project_dir();
    let r = agents::resolve(&root, &agent, &shipped);
    if !r.problems.is_empty() {
        return Exit::Fail(format!(
            "[spec-flow] the model routing in .claude/spec-flow.config.json cannot be applied:\n\n  - {}\
             \n\nFix the file, or remove its \"agents\" block to fall back to the routing this plugin ships. \
             This is a denial rather than a shrug because a routing block that reads as though it works and \
             routes nothing is the failure this engine exists to close.\n",
            r.problems.join("\n  - ")
        ));
    }
    // `state_dir` makes the directory: called only for a line to write, so a
    // repository that never adopted the engine is left as it was.
    let log = || state::state_dir(&root).join("model-routes.log");
    let shipped_meta = agents::shipped().get(&agent);
    if r.model_source == Source::Project {
        state::append_unique(
            &log(),
            &format!(
                "{agent} -> {} (project override; shipped default is {})",
                r.model,
                shipped_meta
                    .map(|a| a.model.as_str())
                    .filter(|m| !m.is_empty())
                    .unwrap_or("none")
            ),
        );
    }
    if r.effort_source == Source::Project {
        state::append_unique(
            &log(),
            &format!(
                "{agent} effort -> {} (project override; shipped default is {})",
                r.effort,
                shipped_meta
                    .map(|a| a.effort.as_str())
                    .filter(|e| !e.is_empty())
                    .unwrap_or("none")
            ),
        );
    }
    let asked = |key: &str| {
        spawn
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    // What the orchestrator asked for, recorded during a run, where it is
    // the orchestrator's: outside one a spawn is the person's own.
    let in_run = state::is_run_phase(&state::read_phase(&root));
    for (key, want) in [("model", &r.model), ("effort", &r.effort)] {
        let got = asked(key);
        if in_run && !got.is_empty() && got != *want {
            state::append_unique(
                &log(),
                &format!("{agent} {key}: the spawn asked for {got}, the route is {want}"),
            );
        }
    }
    // `claude -p` terminates background agents 600 s after its turn ends, and
    // runs hooks with CLAUDE_CODE_SESSION_ATTENDED=0 (ADR-023).
    let attended = std::env::var_os("CLAUDE_CODE_SESSION_ATTENDED").is_none_or(|v| v != "0");
    let mut updated = spawn;
    for (key, want) in [("model", r.model), ("effort", r.effort)] {
        // Nothing to pin: what the spawn asked is dropped all the same, so
        // the orchestrator's choice does not ride in on it.
        if want.is_empty() {
            updated.remove(key);
        } else {
            updated.insert(key.into(), Value::String(want));
        }
    }
    if attended {
        updated.insert("run_in_background".into(), Value::Bool(true));
    }
    Exit::Say(
        json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "updatedInput": updated}})
            .to_string(),
    )
}
