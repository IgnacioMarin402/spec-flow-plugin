//! This plugin's agents: which tier and effort each runs on and who decided
//! it (ADR-014, ADR-060), the escalation budgets (ADR-038), who a spawn or a SendMessage
//! is for, and what a stopped agent handed back.

pub mod blocks;
pub mod handback;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::jsre::Re;
use crate::payload::{AgentCall, js_string};
use crate::repo::engine;
use crate::state;

/// The tiers a spawn may be routed to — measured: a hook rewriting a spawn's
/// `model` to a full id is refused as a schema error (ADR-014).
pub const ALIASES: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

/// What a frontmatter (ADR-015) or a project route may declare; `model-route`
/// writes the resolved one into every spawn (ADR-060).
pub const EFFORT_LEVELS: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];

/// What a shipped agent's frontmatter declares. `effort` `""` declares none,
/// which the repository's own check refuses: an agent with none would follow
/// the session (ADR-060).
#[derive(Clone, Debug, PartialEq)]
pub struct Agent {
    pub model: String,
    pub effort: String,
}

static NAME_FIELD: LazyLock<Re> = LazyLock::new(|| Re::new(r"^name:[ \t]*(\S+)", "m"));
static MODEL_FIELD: LazyLock<Re> = LazyLock::new(|| Re::new(r"^model:[ \t]*(\S+)", "m"));
static EFFORT_FIELD: LazyLock<Re> = LazyLock::new(|| Re::new(r"^effort:[ \t]*(\S+)", "m"));

/// `<engine>/agents`, never the consuming repository's.
pub fn agents_dir() -> PathBuf {
    engine::root().join("agents")
}

/// What each agent in `dir` declares, read off the frontmatter Claude Code
/// obeys — a second copy would be a claim about the routing. Empty when
/// unreadable, which every caller treats as "no opinion".
pub fn shipped_in(dir: &Path) -> BTreeMap<String, Agent> {
    let mut agents = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return agents;
    };
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".md"))
        .collect();
    names.sort();
    for file in names {
        let Some(text) = state::read_text(&dir.join(&file)) else {
            continue;
        };
        let Some(rest) = text.strip_prefix("---") else {
            continue;
        };
        let Some(end) = rest.find("\n---") else {
            continue;
        };
        let head = &rest[..end];
        let name = NAME_FIELD.exec(head).map_or_else(
            || file.trim_end_matches(".md").to_string(),
            |m| m.group(1).into(),
        );
        let Some(model) = MODEL_FIELD.exec(head) else {
            continue;
        };
        let effort = EFFORT_FIELD.exec(head).map_or("", |m| m.group(1));
        agents.insert(
            name.to_lowercase(),
            Agent {
                model: model.group(1).into(),
                effort: effort.into(),
            },
        );
    }
    agents
}

/// What each shipped agent declares. Read once: what ships does not change
/// while a hook runs.
pub fn shipped() -> &'static BTreeMap<String, Agent> {
    static SHIPPED: OnceLock<BTreeMap<String, Agent>> = OnceLock::new();
    SHIPPED.get_or_init(|| shipped_in(&agents_dir()))
}

/// The shipped agents' names, sorted.
pub fn roles() -> Vec<String> {
    shipped().keys().cloned().collect()
}

/// Agent name → tier.
pub fn shipped_routing() -> BTreeMap<String, String> {
    shipped()
        .iter()
        .map(|(n, a)| (n.clone(), a.model.clone()))
        .collect()
}

/// `.claude/spec-flow.config.json`: run-scoped settings, not the
/// architectural contract — a cost knob there would move `contract_version`
/// for every adopter.
pub fn project_config_path(root: &Path) -> PathBuf {
    root.join(".claude").join("spec-flow.config.json")
}

/// That file's settings, read the one way every reader reads them — the
/// caps, the routing, the run-start check and the live view (ADR-047). An
/// empty file has none and no problem; one that does not parse, or is not an
/// object, has none and says why. A BOM is not part of the JSON.
pub fn project_config(text: &str) -> (Map<String, Value>, String) {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    if text.trim().is_empty() {
        return (Map::new(), String::new());
    }
    match serde_json::from_str::<Value>(text) {
        Err(e) => (
            Map::new(),
            format!("does not parse as JSON ({e}), so none of its settings apply"),
        ),
        Ok(Value::Object(m)) => (m, String::new()),
        Ok(_) => (
            Map::new(),
            "is not a JSON object, so none of its settings apply".into(),
        ),
    }
}

/// One escalation role's cap, its default and its counter (ADR-038).
pub struct Budget {
    pub key: &'static str,
    pub fallback: i64,
    pub counter: &'static str,
}

/// The roles with a budget, in the order they are reported.
pub const BUDGET_ROLES: [&str; 2] = ["planner", "architect"];

/// What opus-budget denies at and what the live view shows.
pub fn budget(role: &str) -> Option<Budget> {
    match role {
        "planner" => Some(Budget {
            key: "max_opus_calls",
            fallback: 6,
            counter: "opus_calls",
        }),
        "architect" => Some(Budget {
            key: "max_architect_calls",
            fallback: 3,
            counter: "architect_calls",
        }),
        _ => None,
    }
}

// Digits only: Number() would read "0x10" as 16 and "1e1" as 10.
static DIGITS_ONLY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*[0-9]+\s*$").unwrap());

/// A role's cap from the text of `.claude/spec-flow.config.json`: its default
/// when unset or unreadable, -1 when set to anything that is not a whole
/// number of calls — no count compares true against it as a cap, so a caller
/// must deny instead.
pub fn budget_cap(config_text: &str, role: &str) -> i64 {
    let Some(b) = budget(role) else { return -1 };
    let (settings, _) = project_config(config_text);
    let Some(v) = settings.get(b.key) else {
        return b.fallback;
    };
    let f = match v {
        Value::Number(n) => n.as_f64().unwrap_or(-1.0),
        Value::String(s) if DIGITS_ONLY.is_match(s) => s.trim().parse::<f64>().unwrap_or(-1.0),
        _ => return -1,
    };
    if f < 0.0 || f != f.trunc() || f > f64::from(i32::MAX) {
        return -1;
    }
    f as i64
}

/// Every field a spawn or a SendMessage may name its agent in: on a
/// SendMessage the key differs across builds.
pub fn nameish_fields(input: &Map<String, Value>) -> Vec<String> {
    [
        "subagent_type",
        "subagentType",
        "agent_type",
        "agent_id",
        "agentId",
        "agent",
        "name",
        "recipient",
        "to",
    ]
    .iter()
    .filter_map(|k| input.get(*k)?.as_str().map(String::from))
    .collect()
}

/// The candidate the fields name as a whole word, case-insensitive and
/// lowercased, or `""`. Getting either wrong fails OPEN and silently:
/// arm-gate would not arm the phase.
pub fn match_agent<S: AsRef<str>>(nameish: &[String], candidates: &[S]) -> String {
    if candidates.is_empty() {
        return String::new();
    }
    let alternatives: Vec<String> = candidates
        .iter()
        .map(|c| regex::escape(c.as_ref()))
        .collect();
    let re = Regex::new(&format!(
        "(?i)(^|[^a-zA-Z])({})($|[^a-zA-Z])",
        alternatives.join("|")
    ))
    .unwrap();
    re.captures(&nameish.join(" "))
        .map_or_else(String::new, |m| m[2].to_lowercase())
}

/// One agent's route as the project declares it: a tier, an effort, or
/// both. `""` leaves that half to the agent's frontmatter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Route {
    pub model: String,
    pub effort: String,
}

/// The project's overrides, plus everything wrong with them. Problems are
/// returned, not swallowed: a typo'd agent name reads as though it routes
/// something and routes nothing, forever. A file that does not parse routes
/// nothing, as it caps nothing. An entry is a tier (`"haiku"`) or an object
/// naming `model`, `effort` or both (ADR-060).
pub fn project_routing(
    root: &Path,
    shipped: &BTreeMap<String, String>,
) -> (BTreeMap<String, Route>, Vec<String>) {
    let mut routing = BTreeMap::new();
    let mut problems = Vec::new();
    let Some(text) = state::read_text(&project_config_path(root)) else {
        return (routing, problems);
    };
    let (settings, _) = project_config(&text);
    let Some(declared) = settings.get("agents") else {
        return (routing, problems);
    };
    let Value::Object(m) = declared else {
        problems.push(
            r#""agents" is not an object mapping an agent name to a tier, so nothing in it can be applied."#
                .into(),
        );
        return (routing, problems);
    };
    let known: Vec<&str> = shipped.keys().map(String::as_str).collect();
    let bad_tier = |raw: &str, v: &Value| {
        format!(
            r#""agents": {{ "{raw}": {v} }} is not one of {}. A spawn only accepts a tier — a full model id is refused by the tool call itself."#,
            ALIASES.join(", ")
        )
    };
    // A map's keys are sorted: the problems come in one order every time.
    for (raw, entry) in m {
        let name = raw.to_lowercase();
        if !known.is_empty() && !known.contains(&name.as_str()) {
            problems.push(format!(
                r#""agents": {{ "{raw}": ... }} names no agent this plugin ships ({}). A name nothing matches routes nothing, and reads exactly like a routing that works."#,
                known.join(", ")
            ));
            continue;
        }
        match entry {
            Value::String(t) if ALIASES.contains(&t.as_str()) => {
                routing.insert(
                    name,
                    Route {
                        model: t.clone(),
                        effort: String::new(),
                    },
                );
            }
            Value::Object(o) => {
                let mut route = Route::default();
                let mut ok = true;
                for (k, v) in o {
                    match (k.as_str(), v) {
                        ("model", Value::String(t)) if ALIASES.contains(&t.as_str()) => {
                            route.model = t.clone();
                        }
                        ("model", _) => {
                            problems.push(bad_tier(raw, entry));
                            ok = false;
                        }
                        ("effort", Value::String(e)) if EFFORT_LEVELS.contains(&e.as_str()) => {
                            route.effort = e.clone();
                        }
                        ("effort", _) => {
                            problems.push(format!(
                                r#""agents": {{ "{raw}": {entry} }} names an effort that is not one of {}."#,
                                EFFORT_LEVELS.join(", ")
                            ));
                            ok = false;
                        }
                        _ => {
                            problems.push(format!(
                                r#""agents": {{ "{raw}": {entry} }} holds "{k}", which routes nothing: an entry names a "model", an "effort", or both."#
                            ));
                            ok = false;
                        }
                    }
                }
                if ok && route == Route::default() {
                    problems.push(format!(
                        r#""agents": {{ "{raw}": {{}} }} routes nothing: name a "model", an "effort", or both."#
                    ));
                } else if ok {
                    routing.insert(name, route);
                }
            }
            _ => problems.push(bad_tier(raw, entry)),
        }
    }
    (routing, problems)
}

/// Who decided a value an agent runs on.
#[derive(Debug, PartialEq)]
pub enum Source {
    /// What the agent ships with.
    Default,
    /// The project, re-routing it.
    Project,
}

/// The tier and effort `agent` will run on, and who decided each. `Project`
/// only when the override differs from the shipped value: restating it is
/// not a re-route.
pub struct Resolved {
    pub model: String,
    pub model_source: Source,
    pub effort: String,
    pub effort_source: Source,
    pub problems: Vec<String>,
}

pub fn resolve(root: &Path, agent: &str, tiers: &BTreeMap<String, String>) -> Resolved {
    let name = agent.to_lowercase();
    let (routing, problems) = project_routing(root, tiers);
    let route = routing.get(&name).cloned().unwrap_or_default();
    let pick = |over: &str, fallback: String| {
        if !over.is_empty() && over != fallback {
            (over.to_string(), Source::Project)
        } else {
            (fallback, Source::Default)
        }
    };
    let (model, model_source) = pick(&route.model, tiers.get(&name).cloned().unwrap_or_default());
    let (effort, effort_source) = pick(
        &route.effort,
        shipped()
            .get(&name)
            .map(|a| a.effort.clone())
            .unwrap_or_default(),
    );
    Resolved {
        model,
        model_source,
        effort,
        effort_source,
        problems,
    }
}

/// A value read from the session's settings or environment, and where.
#[derive(Clone, Debug)]
pub struct Found {
    pub value: String,
    pub source: String,
}

/// The project's Claude Code settings files, lowest precedence first.
pub fn settings_layers(root: &Path) -> Vec<(&'static str, Map<String, Value>)> {
    [".claude/settings.json", ".claude/settings.local.json"]
        .iter()
        .filter_map(|label| {
            let text = state::read_text(&root.join(label))?;
            match serde_json::from_str::<Value>(&text) {
                Ok(Value::Object(m)) => Some((*label, m)),
                _ => None,
            }
        })
        .collect()
}

/// A settings file's `env` entry for `key`, when set to something.
pub fn env_str<'a>(settings: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    settings
        .get("env")?
        .as_object()?
        .get(key)?
        .as_str()
        .filter(|v| !v.is_empty())
}

/// `CLAUDE_CODE_EFFORT_LEVEL` as the session sets it: the shell first, then
/// the settings files' `env` blocks. Measured on 2.1.294 and 2.1.337: it beats
/// every agent's effort, a spawn's own and a hook's rewrite alike, so while it
/// is set no route's effort applies (ADR-060).
pub fn session_effort_override(root: &Path) -> Option<Found> {
    if let Ok(v) = std::env::var("CLAUDE_CODE_EFFORT_LEVEL")
        && !v.is_empty()
    {
        return Some(Found {
            value: v,
            source: "the environment".into(),
        });
    }
    settings_layers(root).iter().rev().find_map(|(label, s)| {
        Some(Found {
            value: env_str(s, "CLAUDE_CODE_EFFORT_LEVEL")?.into(),
            source: (*label).into(),
        })
    })
}

static WORD_ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9_-]+$").unwrap());

/// The session's record of a subagent a SendMessage's `to` names, beside its
/// transcript.
pub struct Recipient {
    pub to: String,
    pub file: PathBuf,
}

/// That record, or `None` when `to` is not an id or there is no transcript to
/// look beside.
pub fn recipient_record(to: &str, transcript: &str) -> Option<Recipient> {
    if !WORD_ID.is_match(to) || transcript.is_empty() {
        return None;
    }
    let dir = transcript.strip_suffix(".jsonl").unwrap_or(transcript);
    Some(Recipient {
        to: to.into(),
        file: Path::new(dir)
            .join("subagents")
            .join(format!("agent-{to}.jsonl")),
    })
}

/// The agent type a SendMessage is for, as the session recorded it at the
/// spawn: an id says nothing of the role (ADR-035).
pub fn recipient_type(rec: &Recipient) -> String {
    let meta = rec.file.with_extension("meta.json");
    let Some(text) = state::read_text(&meta) else {
        return String::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => js_string(m.get("agentType")),
        _ => String::new(),
    }
}

/// A resume after the agent's prompt cache expired.
pub struct Cold {
    pub to: String,
    pub agent: String,
    pub age_min: f64,
    pub ttl_min: u32,
    pub context: i64,
}

#[derive(Deserialize)]
struct UsageEntry {
    message: UsageMessage,
}

#[derive(Deserialize)]
struct UsageMessage {
    usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: f64,
    #[serde(default)]
    cache_read_input_tokens: f64,
    #[serde(default)]
    cache_creation_input_tokens: f64,
    #[serde(default)]
    cache_creation: CacheSplit,
}

#[derive(Deserialize, Default)]
struct CacheSplit {
    #[serde(default)]
    ephemeral_1h_input_tokens: f64,
    #[serde(default)]
    ephemeral_5m_input_tokens: f64,
}

/// Whether a SendMessage to `to` would resume one of this plugin's agents
/// after its cache expired (ADR-025), or `None` when it cannot tell — and
/// every caller reads `None` as "not cold": a guess would deny work.
pub fn cold_resume(to: &str, transcript: &str) -> Option<Cold> {
    let rec = recipient_record(to, transcript)?;
    let typ = recipient_type(&rec);
    let age = state::age(&rec.file)?;
    let text = state::read_text(&rec.file)?;
    let agent = match_agent(&[typ], &roles());
    if agent.is_empty() {
        return None;
    }
    // The TTL is read off the agent's own last cache write: a subagent writes
    // 5-minute entries and a session 1-hour ones (measured).
    let (mut ttl, mut context) = (0, 0i64);
    for line in text.split('\n').rev() {
        if ttl != 0 {
            break;
        }
        if !line.contains(r#""usage""#) {
            continue;
        }
        let Ok(UsageEntry {
            message: UsageMessage { usage: Some(u) },
        }) = serde_json::from_str(line)
        else {
            continue;
        };
        if context == 0 {
            context =
                (u.input_tokens + u.cache_read_input_tokens + u.cache_creation_input_tokens) as i64;
        }
        if u.cache_creation.ephemeral_1h_input_tokens > 0.0 {
            ttl = 60;
        } else if u.cache_creation.ephemeral_5m_input_tokens > 0.0 {
            ttl = 5;
        }
    }
    if ttl == 0 {
        return None;
    }
    // The file's last write is AFTER the request that last touched the cache,
    // so this can only understate the age: a resume it calls cold is cold.
    let age_min = age.as_secs_f64() / 60.0;
    if age_min <= f64::from(ttl) {
        return None;
    }
    Some(Cold {
        to: rec.to,
        agent,
        age_min,
        ttl_min: ttl,
        context,
    })
}

/// The roles each phase dispatches, read off both commands. The implementer
/// is absent: engaging it moves the phase, which is arm-gate's.
pub fn dispatched_in(phase: &str) -> Option<&'static [&'static str]> {
    match phase {
        "spec" => Some(&["spec-writer"]),
        "plan" => Some(&["planner"]),
        "review" => Some(&["reviewer", "planner"]),
        "implement" => Some(&["architect", "planner", "spec-writer"]),
        "blocked" => Some(&[]),
        _ => None,
    }
}

/// Writes one `dispatch` line to run-trace.log: `agent=`, not `type=`, which
/// stats reads as an agent's return. Every value is whitespace-free, because
/// the log is read back by a whitespace split.
pub fn record_dispatch(
    root: &Path,
    call: &AgentCall,
    phase: &str,
    agent: &str,
    result: &str,
    why: &str,
    extra: &[(&str, &str)],
) {
    fn safe(v: &str) -> String {
        let v: String = v
            .chars()
            .filter(|c| !matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C'))
            .collect();
        if v.is_empty() { "-".into() } else { v }
    }
    let session = [&call.session_id, &call.session_id_camel]
        .iter()
        .find_map(|v| v.as_ref()?.as_str().filter(|s| WORD_ID.is_match(s)))
        .map_or_else(String::new, |s| format!(" session={s}"));
    let tool = call.tool();
    let fields = [
        ("agent", agent),
        ("tool", tool.as_str()),
        ("result", result),
        ("why", why),
    ];
    let parts: Vec<String> = fields
        .iter()
        .chain(extra)
        .map(|(k, v)| format!("{k}={}", safe(v)))
        .collect();
    state::append_line(
        &state::state_dir(root).join("run-trace.log"),
        &format!(
            "{} phase={}{session} dispatch {}",
            state::now_iso(),
            safe(phase),
            parts.join(" ")
        ),
    );
}

// Its work order, in either separator: Windows names
// `specflow\x\milestones\M2.md`.
static WORK_ORDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"specflow[\\/]([^\\/\t\n\x0C\r "'`]+)[\\/]milestones[\\/](M[0-9]+)\.md"#).unwrap()
});
static BARE_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"milestones[\\/](M[0-9]+)\.md").unwrap());
static BARE_GUARD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-z0-9_.-][\\/]?$").unwrap());

/// The milestone an implementer's spawn works on: the first work order its
/// prompt names, else a bare `milestones/<Mk>.md` starting a path, with no
/// change (`""`). `None` when it names neither. One reading for every reader:
/// the live view finds the agent a record names by it.
pub fn milestone_ref(prompt: Option<&Value>) -> Option<(String, String)> {
    let text = prompt?.as_str()?;
    if let Some(m) = WORK_ORDER.captures(text) {
        return Some((m[1].into(), m[2].into()));
    }
    // `docs/milestones/M1.md` is some other file: what precedes must not be a
    // path segment.
    BARE_REF
        .captures_iter(text)
        .find(|m| !BARE_GUARD.is_match(&text[..m.get(0).unwrap().start()]))
        .map(|m| (String::new(), m[1].into()))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn project_config_reads_one_way() {
        // A file written after a byte-order mark is the same file.
        let (s, p) = project_config("\u{FEFF}{\"max_opus_calls\": 2}");
        assert_eq!(
            (Value::Object(s), p.as_str()),
            (json!({"max_opus_calls": 2}), "")
        );
        for text in ["", "  \n", "\u{FEFF}"] {
            let (s, p) = project_config(text);
            assert!(
                s.is_empty() && p.is_empty(),
                "an empty file {text:?} sets something"
            );
        }
        let (_, p) = project_config(r#"{ "max_opus_calls": 2, }"#);
        assert!(p.contains("does not parse as JSON"), "{p}");
        for text in ["null", "[]", "6", r#""six""#] {
            let (s, p) = project_config(text);
            assert!(
                s.is_empty() && p.contains("not a JSON object"),
                "{text}: {p}"
            );
        }
    }

    #[test]
    fn milestone_ref_reads_the_work_order() {
        let some = |c: &str, m: &str| Some((c.to_string(), m.to_string()));
        for (prompt, want) in [
            // The work order, in either separator.
            (
                json!("implement specflow/add-users/milestones/M2.md per the plan"),
                some("add-users", "M2"),
            ),
            (
                json!(r"implement C:\repo\specflow\add-users\milestones\M2.md"),
                some("add-users", "M2"),
            ),
            (
                json!("`specflow/add-users/milestones/M12.md`"),
                some("add-users", "M12"),
            ),
            // The work order wins over a milestone file named before it.
            (
                json!(
                    "see docs/milestones/M1.md, then implement specflow/add-users/milestones/M2.md"
                ),
                some("add-users", "M2"),
            ),
            (
                json!("after milestones/M1.md, implement specflow/add-users/milestones/M2.md"),
                some("add-users", "M2"),
            ),
            // A bare milestones/<Mk>.md names the milestone; one deeper in a path names nothing.
            (
                json!("re-read plan.md and milestones/M3.md"),
                some("", "M3"),
            ),
            (json!(r"re-read `milestones\M3.md`"), some("", "M3")),
            (json!("see docs/milestones/M1.md"), None),
            (json!("see ./milestones/M1.md"), None),
            (json!("implement the plan"), None),
            (json!("specflow/add-users/plan.md"), None),
            (json!(null), None),
            (
                json!({"prompt": "specflow/add-users/milestones/M2.md"}),
                None,
            ),
        ] {
            assert_eq!(milestone_ref(Some(&prompt)), want, "{prompt}");
        }
        assert_eq!(milestone_ref(None), None);
    }

    #[test]
    fn budget_cap_is_a_whole_number_of_calls() {
        let cap_of = |v: Value| {
            budget_cap(
                &json!({ "max_architect_calls": v }).to_string(),
                "architect",
            )
        };
        // Number() reads each of these as a count, and a fraction is no number
        // of calls: none is what a person set. Nor is null, which reads as no cap.
        for v in [
            json!(true),
            json!(false),
            json!([5]),
            json!([]),
            json!(""),
            json!("  "),
            json!("six"),
            json!({}),
            json!(-1),
            json!(2.5),
            json!("2.5"),
            json!("0x10"),
            json!("1e1"),
            json!("-1"),
            json!(null),
        ] {
            assert_eq!(cap_of(v.clone()), -1, "{v} read as a cap");
        }
        for (v, want) in [
            (json!(0), 0),
            (json!(3), 3),
            (json!("4"), 4),
            (json!(" 5 "), 5),
        ] {
            assert_eq!(cap_of(v.clone()), want, "{v}");
        }
        for text in ["", "{ not json", "{}", "null", "[]", "6"] {
            assert_eq!(budget_cap(text, "planner"), 6, "{text:?}: want the default");
        }
        assert_eq!(budget_cap("", "architect"), 3);
        assert_eq!(budget_cap("\u{FEFF}{\"max_opus_calls\": 2}", "planner"), 2);
        assert_eq!(
            budget_cap("\u{FEFF}{\"max_architect_calls\": \"three\"}", "architect"),
            -1
        );
    }

    #[test]
    fn match_agent_reads_a_whole_word() {
        let roles = ["planner", "architect", "implementer"];
        let names = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            match_agent(&names(&["spec-flow:Planner"]), &roles),
            "planner"
        );
        assert_eq!(match_agent(&names(&["replanner"]), &roles), "");
        assert_eq!(
            match_agent(&names(&["x", "architect"]), &roles),
            "architect"
        );
        assert_eq!(match_agent(&names(&["planner"]), &[] as &[&str]), "");
    }

    #[test]
    fn shipped_reads_the_frontmatter() {
        let dir = std::env::temp_dir().join(format!("spec-flow-agents-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(
            dir.join("a.md"),
            "---\r\nname: Alpha\r\nmodel: opus\r\neffort: high\r\n---\nbody",
        )
        .unwrap();
        std::fs::write(dir.join("b.md"), "---\nmodel: sonnet\n---\n").unwrap();
        std::fs::write(dir.join("c.md"), "---\nname: c\n---\nmodel: opus\n").unwrap();
        std::fs::write(dir.join("d.txt"), "---\nmodel: opus\n---\n").unwrap();
        let got = shipped_in(&dir);
        let _ = std::fs::remove_dir_all(&dir);
        let agent = |m: &str, e: &str| Agent {
            model: m.into(),
            effort: e.into(),
        };
        assert_eq!(
            got.into_iter().collect::<Vec<_>>(),
            [
                ("alpha".to_string(), agent("opus", "high")),
                ("b".to_string(), agent("sonnet", ""))
            ]
        );
    }
}
