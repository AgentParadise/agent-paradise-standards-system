//! Mechanical hooks: `hooks/hooks.yaml` (section 15).
//!
//! A skill asks an agent to do something; a hook makes the harness do it. This
//! module owns the typed declaration and the rules that need only the file
//! itself ([`HookManifest::problems`]). Rules that need the rest of the recipe
//! (does the hook's tool exist?) live in [`crate::validate`].
//!
//! Nothing here runs a hook. A launcher compiles the declaration into its
//! harness's native configuration, and refuses to launch when that harness
//! cannot provide a [`Capability`] the recipe requires.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt;

use crate::contract::is_slug;
use crate::schema::{deserialize_rejecting_null, list_rejecting_null};

/// Optional directory that holds [`HOOKS_FILE`] and nothing else.
pub const HOOKS_DIR: &str = "hooks";

/// The one file of [`HOOKS_DIR`].
pub const HOOKS_FILE: &str = "hooks.yaml";

/// Bounds of [`Hook::timeout_ms`], inclusive.
pub const TIMEOUT_MS: std::ops::RangeInclusive<u32> = 50..=600_000;

/// Bounds of [`Hook::max_continuations`], inclusive.
pub const MAX_CONTINUATIONS: std::ops::RangeInclusive<u32> = 1..=10;

/// The version marker of `hooks/hooks.yaml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HooksSchema {
    /// The only version so far.
    #[serde(rename = "apss.recipe-hooks/v1")]
    V1,
}

/// Something a harness must be able to do for a hook to mean what it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Add text to the model's context when a session starts.
    SessionStartContext,
    /// Stop a tool call before it runs.
    PreToolBlock,
    /// Add text to the model's context before a tool call.
    PreToolContext,
    /// Stop the tool call when the hook itself crashes, hangs or is missing.
    PreToolFailClosed,
    /// Add text to the model's context after a tool call.
    PostToolContext,
    /// Make an agent that wants to finish continue.
    StopContinue,
}

impl fmt::Display for Capability {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SessionStartContext => "session_start_context",
            Self::PreToolBlock => "pre_tool_block",
            Self::PreToolContext => "pre_tool_context",
            Self::PreToolFailClosed => "pre_tool_fail_closed",
            Self::PostToolContext => "post_tool_context",
            Self::StopContinue => "stop_continue",
        })
    }
}

/// When a hook runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HookEvent {
    /// Once, before the first model call.
    SessionStart,
    /// Before a tool call.
    PreTool,
    /// After a tool call.
    PostTool,
    /// When the agent wants to finish.
    Stop,
}

/// A class of tool, independent of what a harness calls its tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    /// Reads or searches files.
    Read,
    /// Creates or replaces a file.
    Write,
    /// Changes part of a file.
    Edit,
    /// Runs a command line.
    Shell,
    /// Any MCP tool.
    Mcp,
}

/// What a hook's verdict does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HookEffect {
    /// A refusal stops the tool call.
    Block,
    /// A refusal makes the agent continue.
    Continue,
    /// The verdict's text reaches the model.
    Context,
}

/// What happens when the hook gives no verdict: it crashed, ran out of time,
/// was missing, or answered with something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnFailure {
    /// The tool call is refused.
    Deny,
    /// The run goes on and the failure is recorded.
    Warn,
}

/// Which tool calls a `pre-tool` or `post-tool` hook sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookMatch {
    /// At least one kind of tool.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub tools: Vec<ToolKind>,
    /// Globs relative to the workspace. Empty means every path.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "list_rejecting_null"
    )]
    pub paths: Vec<String>,
}

/// The recipe-provided tool a hook runs. There is no field for a command line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookRun {
    /// A `tools/<ref>/` whose protocol is `subprocess`.
    pub tool: String,
    /// Fixed arguments after the tool's own.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "list_rejecting_null"
    )]
    pub args: Vec<String>,
}

/// One hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    /// Unique in the file.
    pub id: String,
    /// Human-readable description. Informative only.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub description: Option<String>,
    /// When it runs.
    pub event: HookEvent,
    /// Which tool calls it sees. Required for tool events, refused for others.
    #[serde(
        default,
        rename = "match",
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub matcher: Option<HookMatch>,
    /// What it runs.
    pub run: HookRun,
    /// What its verdict does.
    pub effect: HookEffect,
    /// What happens without a verdict.
    pub on_failure: OnFailure,
    /// Its time limit, within [`TIMEOUT_MS`].
    pub timeout_ms: u32,
    /// How often a stop hook may make the agent continue. Stop hooks only.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub max_continuations: Option<u32>,
    /// Always `true` on a stop hook, refused on others.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub verify_after_exit: Option<bool>,
}

impl Hook {
    /// The capabilities this hook cannot work without, or `None` when its
    /// event cannot deliver its effect.
    pub fn needs(&self) -> Option<BTreeSet<Capability>> {
        let effect = match (self.event, self.effect) {
            (HookEvent::SessionStart, HookEffect::Context) => Capability::SessionStartContext,
            (HookEvent::PreTool, HookEffect::Block) => Capability::PreToolBlock,
            (HookEvent::PreTool, HookEffect::Context) => Capability::PreToolContext,
            (HookEvent::PostTool, HookEffect::Context) => Capability::PostToolContext,
            (HookEvent::Stop, HookEffect::Continue) => Capability::StopContinue,
            _ => return None,
        };
        let mut needs = BTreeSet::from([effect]);
        if self.on_failure == OnFailure::Deny {
            needs.insert(Capability::PreToolFailClosed);
        }
        Some(needs)
    }

    fn problems(&self) -> Vec<String> {
        let is_tool_event = matches!(self.event, HookEvent::PreTool | HookEvent::PostTool);
        let is_stop = self.event == HookEvent::Stop;
        let mut found = Vec::new();
        let mut refuse = |bad: bool, why: &str| {
            if bad {
                found.push(format!("hook '{}': {why}", self.id));
            }
        };
        refuse(
            !is_slug(&self.id),
            "id must be lowercase words joined by hyphens",
        );
        refuse(
            !is_slug(&self.run.tool),
            "run.tool must be lowercase words joined by hyphens",
        );
        refuse(
            self.needs().is_none(),
            "this event cannot deliver this effect",
        );
        refuse(
            is_tool_event != self.matcher.is_some(),
            "match is required on pre-tool and post-tool, and refused elsewhere",
        );
        refuse(
            self.on_failure == OnFailure::Deny && self.effect != HookEffect::Block,
            "only a hook that blocks can deny on failure",
        );
        refuse(
            !TIMEOUT_MS.contains(&self.timeout_ms),
            "timeout_ms must be from 50 to 600000",
        );
        refuse(
            is_stop != self.max_continuations.is_some(),
            "max_continuations is required on stop, and refused elsewhere",
        );
        refuse(
            self.max_continuations
                .is_some_and(|n| !MAX_CONTINUATIONS.contains(&n)),
            "max_continuations must be from 1 to 10",
        );
        refuse(
            self.verify_after_exit != is_stop.then_some(true),
            "verify_after_exit must be true on stop, and is refused elsewhere",
        );
        if let Some(matcher) = &self.matcher {
            refuse(
                matcher.tools.is_empty(),
                "match.tools must name a kind of tool",
            );
            refuse(
                !matcher.paths.iter().all(|path| is_below_workspace(path)),
                "match.paths must be relative to the workspace, without empty, . or .. parts",
            );
            refuse(
                !matcher.paths.is_empty() && matcher.tools.contains(&ToolKind::Shell),
                "match.paths cannot scope a shell hook: a command can write any path",
            );
        }
        found
    }
}

/// `hooks/hooks.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HookManifest {
    /// Version marker.
    pub schema: HooksSchema,
    /// What a launcher must have in its harness, or refuse to launch.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub required_capabilities: Vec<Capability>,
    /// At least one.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub hooks: Vec<Hook>,
}

impl HookManifest {
    /// Every rule of section 15 this file breaks on its own, in file order.
    pub fn problems(&self) -> Vec<String> {
        let mut found: Vec<String> = self.hooks.iter().flat_map(Hook::problems).collect();
        if self.hooks.is_empty() {
            found.push("hooks must hold at least one hook".to_string());
        }
        let mut seen = BTreeSet::new();
        for hook in &self.hooks {
            if !seen.insert(hook.id.as_str()) {
                found.push(format!("hook '{}': the id is used twice", hook.id));
            }
        }
        found
    }

    /// For each hook, the capabilities it needs and the file does not require.
    pub fn undeclared_capabilities(&self) -> Vec<(&str, Vec<Capability>)> {
        self.hooks
            .iter()
            .filter_map(|hook| {
                let missing = lacking(&hook.needs()?, &self.required_capabilities);
                (!missing.is_empty()).then_some((hook.id.as_str(), missing))
            })
            .collect()
    }

    /// The required capabilities that `provided` lacks. A launcher MUST refuse
    /// to launch unless this is empty.
    pub fn missing_from(&self, provided: &[Capability]) -> Vec<Capability> {
        lacking(
            &self.required_capabilities.iter().copied().collect(),
            provided,
        )
    }
}

/// Whether a glob can match at all. Paths are compared relative to the
/// workspace and normalized, so `/src/**`, `./a` and `a/../b` never match and a
/// guard on them would watch nothing.
fn is_below_workspace(glob: &str) -> bool {
    glob.split('/')
        .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn lacking(needed: &BTreeSet<Capability>, held: &[Capability]) -> Vec<Capability> {
    needed
        .iter()
        .filter(|c| !held.contains(c))
        .copied()
        .collect()
}
