//! Versioned tool contracts: the optional `contract` of a `tool.yaml`
//! (section 5.3).
//!
//! A contract tells a harness-independent caller which operations a subprocess
//! tool has, what each argument may hold, and what each exit code means.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::schema::{deserialize_rejecting_null, list_rejecting_null};

/// Bounds of [`ToolContract::timeout_s`], inclusive.
pub const TIMEOUT_S: std::ops::RangeInclusive<u32> = 1..=14_400;

/// The regular expressions this standard allows (section 5.3): what common
/// engines read the same way.
const PATTERN_GRAMMAR: &str = r"(?x)\A(?:
    \( (?:\?:)?                                            # ( or (?:
  | [|^$]                                                  # never repeated
  | (?: \\[$(-+./?\[-^{|}]                              # an escaped syntax character
      | \[ \^? (?:\\[-$(-+./?\[-^{|}]|[^\[\]\\^])        # a class, never empty
               (?:\\[-$(-+./?\[-^{|}]|[^\[\]\\])* \]
      | \)
      | [^\\\[\](){}*+?|^$]                               # any other character
    ) (?: (?:[*+?]|\{[0-9]+(?:,[0-9]*)?\}) \?? )?         # repeated
)*\z";

/// Inside a class, some engines read these as set operations.
const SET_OPERATIONS: [&str; 4] = ["&&", "--", "~~", "||"];

fn is_allowed_pattern(pattern: &str) -> bool {
    Regex::new(PATTERN_GRAMMAR)
        .expect("a fixed pattern")
        .is_match(pattern)
        && !SET_OPERATIONS.iter().any(|op| pattern.contains(op))
}

/// Whether `text` matches `pattern` from its first to its last character.
/// `None` when `pattern` is not a regular expression this standard allows.
fn matches_whole(pattern: &str, text: &str) -> Option<bool> {
    if !is_allowed_pattern(pattern) {
        return None;
    }
    // Compiled alone first: "a)|(b" is valid only inside the added group.
    Regex::new(pattern).ok()?;
    Some(
        Regex::new(&format!(r"\A(?:{pattern})\z"))
            .ok()?
            .is_match(text),
    )
}

fn is_like(pattern: &str, text: &str) -> bool {
    matches_whole(pattern, text) == Some(true)
}

/// Lowercase words joined by hyphens, at most 63 characters.
pub(crate) fn is_slug(text: &str) -> bool {
    is_like("[a-z][a-z0-9-]{0,62}", text)
}

fn is_field_name(text: &str) -> bool {
    is_like("[a-z][a-z0-9_]{0,62}", text)
}

fn is_release(text: &str) -> bool {
    is_like(r"[0-9]+\.[0-9]+\.[0-9]+", text)
}

/// The `{field}` names in one argv entry.
fn fields(part: &str) -> BTreeSet<String> {
    Regex::new(r"\{([a-z][a-z0-9_]*)\}")
        .expect("a fixed pattern")
        .captures_iter(part)
        .map(|c| c[1].to_string())
        .collect()
}

/// The only type an input can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InputType {
    /// Text.
    String,
}

/// One argument. It needs exactly one of `pattern` and `enum`: plain text
/// would accept a flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolInput {
    /// Always `string`.
    pub r#type: InputType,
    /// A regular expression for the whole value.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub pattern: Option<String>,
    /// The permitted values.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub r#enum: Option<Vec<String>>,
    /// Human-readable description.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub description: Option<String>,
}

impl ToolInput {
    /// Whether a caller may put `value` on the command line.
    ///
    /// Empty values, values that start with a dash and control characters are
    /// refused here, whatever the pattern says, so no pattern can allow a flag.
    pub fn accepts(&self, value: &str) -> bool {
        let is_unsafe = value.is_empty()
            || value.starts_with('-')
            || value.chars().any(|c| c < '\u{20}' || c == '\u{7f}');
        if is_unsafe {
            return false;
        }
        match (&self.pattern, &self.r#enum) {
            (Some(pattern), None) => is_like(pattern, value),
            (None, Some(values)) => values.iter().any(|v| v == value),
            _ => false,
        }
    }

    fn problem(&self) -> Option<String> {
        match (&self.pattern, &self.r#enum) {
            (Some(pattern), None) => matches_whole(pattern, "").is_none().then(|| {
                format!("pattern '{pattern}' is not a regular expression this standard allows")
            }),
            (None, Some(values)) => (values.is_empty()
                || values.iter().any(|v| !self.accepts(v)))
            .then(|| {
                "enum needs values, and none may be empty, start with a dash or hold a control character"
                    .to_string()
            }),
            _ => Some("needs exactly one of pattern and enum".to_string()),
        }
    }
}

/// The only shape an operation's input can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ObjectType {
    /// A set of named arguments.
    Object,
}

/// The arguments of an operation, written as a closed JSON Schema object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationInput {
    /// Always `object`.
    pub r#type: ObjectType,
    /// Always `false`.
    #[serde(rename = "additionalProperties")]
    pub additional_properties: bool,
    /// Every property's name: no argument is optional.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub required: Vec<String>,
    /// The arguments by name.
    pub properties: BTreeMap<String, ToolInput>,
}

/// What an operation can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Effects {
    /// Nothing.
    ReadOnly,
    /// Nothing, but it uses a remote service's computing time.
    RemoteCompute,
    /// Something.
    Mutating,
}

/// One thing a tool can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operation {
    /// Unique in the contract.
    pub name: String,
    /// Human-readable description.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub description: Option<String>,
    /// Arguments after the tool's `command` and `args`. `{field}` stands for
    /// an input.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub argv: Vec<String>,
    /// The inputs.
    pub input: OperationInput,
    /// What it can change.
    pub effects: Effects,
}

impl Operation {
    fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        if !is_slug(&self.name) {
            found.push("the name must be lowercase words joined by hyphens".to_string());
        }
        if self.argv.is_empty() {
            found.push("argv must not be empty".to_string());
        }
        if self.input.additional_properties {
            found.push("input.additionalProperties must be false".to_string());
        }
        for (name, input) in &self.input.properties {
            if !is_field_name(name) {
                found.push(format!("input '{name}' is not a plain lowercase name"));
            }
            if let Some(problem) = input.problem() {
                found.push(format!("input '{name}' {problem}"));
            }
        }
        for part in &self.argv {
            // "--name={field}" is fine: the option is fixed and only its value varies.
            let option = part.split_once('=').map_or(part.as_str(), |(name, _)| name);
            if part.starts_with('-') && !fields(part).is_empty() && option.contains('{') {
                found.push(format!("argv '{part}' lets an input choose the option"));
            }
        }
        let used: BTreeSet<String> = self.argv.iter().flat_map(|part| fields(part)).collect();
        let required: BTreeSet<String> = self.input.required.iter().cloned().collect();
        let declared: BTreeSet<String> = self.input.properties.keys().cloned().collect();
        if used.is_empty() || used != required || used != declared {
            found.push(
                "the fields in argv, input.required and input.properties must be the same, and at least one"
                    .to_string(),
            );
        }
        found
            .into_iter()
            .map(|why| format!("operation '{}': {why}", self.name))
            .collect()
    }
}

/// What an exit code says about the work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExitClass {
    /// The work was judged and is good.
    Pass,
    /// The work was judged and is not good.
    Fail,
    /// The request was not accepted, and nothing ran.
    Refused,
    /// Something ran, and says nothing about the work.
    NoVerdict,
    /// Nobody knows whether something ran, or still runs.
    Unknown,
}

/// When a caller may repeat a call that ended with an exit code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Retry {
    /// It would say the same.
    Never,
    /// After the work has changed.
    AfterChange,
    /// After the request has been corrected.
    AfterFixOfRequest,
    /// After somebody has looked at what happened.
    InspectFirst,
}

/// The meaning of one exit code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExitCode {
    /// The code. Unique in the contract.
    pub code: u8,
    /// What it says about the work.
    pub class: ExitClass,
    /// When to repeat the call.
    pub retry: Retry,
    /// Human-readable description.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub meaning: Option<String>,
}

/// The program a contract was written against.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Implementation {
    /// `major.minor.patch`.
    pub version: String,
    /// Where its source is. `https` only.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub source_url: Option<String>,
    /// A full commit id, never a branch or a tag.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub commit: Option<String>,
}

/// How a credential reaches the tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CredentialDelivery {
    /// A proxy outside the agent's reach adds it to each request.
    ProxyInjected,
    /// It does not reach the tool.
    None,
}

/// The name of a credential the consumer resolves. Never a value, a path, or
/// the variable that holds one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Credential {
    /// The name.
    pub r#ref: String,
    /// How it reaches the tool.
    pub delivery: CredentialDelivery,
}

/// The `contract` of a `tool.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolContract {
    /// A dotted name, for example `example.build-service`.
    pub id: String,
    /// The contract's own version, `major.minor.patch`.
    pub version: String,
    /// The program it was written against.
    pub implementation: Implementation,
    /// The credential it needs, by name.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub credential: Option<Credential>,
    /// The time limit of one call, within [`TIMEOUT_S`].
    pub timeout_s: u32,
    /// At least one.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub operations: Vec<Operation>,
    /// At least one.
    #[serde(deserialize_with = "list_rejecting_null")]
    pub exit_codes: Vec<ExitCode>,
}

impl ToolContract {
    /// Every rule of section 5.3 this contract breaks.
    pub fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        let mut refuse = |bad: bool, why: &str| {
            if bad {
                found.push(why.to_string());
            }
        };
        refuse(
            !is_like(r"[a-z0-9-]+(\.[a-z0-9-]+)+", &self.id),
            "id must be a dotted lowercase name",
        );
        refuse(
            !is_release(&self.version),
            "version must be major.minor.patch",
        );
        refuse(
            !is_release(&self.implementation.version),
            "implementation.version must be major.minor.patch",
        );
        refuse(
            self.implementation
                .source_url
                .as_ref()
                .is_some_and(|url| !url.starts_with("https://")),
            "implementation.source_url must start with https://",
        );
        refuse(
            self.implementation
                .commit
                .as_ref()
                .is_some_and(|commit| !is_like("[0-9a-f]{40}", commit)),
            "implementation.commit must be a full commit id",
        );
        refuse(
            self.credential.as_ref().is_some_and(|c| !is_slug(&c.r#ref)),
            "credential.ref must be lowercase words joined by hyphens",
        );
        refuse(
            !TIMEOUT_S.contains(&self.timeout_s),
            "timeout_s must be from 1 to 14400",
        );
        refuse(
            self.operations.is_empty(),
            "operations must hold at least one",
        );
        refuse(
            self.exit_codes.is_empty(),
            "exit_codes must hold at least one",
        );
        let names: BTreeSet<&str> = self.operations.iter().map(|o| o.name.as_str()).collect();
        refuse(
            names.len() != self.operations.len(),
            "an operation name is used twice",
        );
        let codes: BTreeSet<u8> = self.exit_codes.iter().map(|c| c.code).collect();
        refuse(
            codes.len() != self.exit_codes.len(),
            "an exit code is used twice",
        );
        found.extend(self.operations.iter().flat_map(Operation::problems));
        found
    }
}
