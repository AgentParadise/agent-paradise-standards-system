//! Versioned tool contracts: the optional `contract` of a `tool.yaml`
//! (section 5.3).
//!
//! A contract tells a harness-independent caller which operations a tool has,
//! what each input may hold, and what each exit code or HTTP status means.

use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use crate::schema::{ToolProtocol, deserialize_rejecting_null, list_rejecting_null};

/// Bounds of [`ToolContract::timeout_s`], inclusive.
pub const TIMEOUT_S: std::ops::RangeInclusive<u32> = 1..=14_400;

/// Bounds of [`HttpStatus::status`], inclusive. A 1xx is never the answer.
pub const HTTP_STATUS: std::ops::RangeInclusive<u16> = 200..=599;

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

/// The `{field}` names in one text.
fn fields(part: &str) -> BTreeSet<String> {
    Regex::new(r"\{([a-z][a-z0-9_]*)\}")
        .expect("a fixed pattern")
        .captures_iter(part)
        .map(|c| c[1].to_string())
        .collect()
}

/// The input that `text` stands for, when it is one `{field}` and nothing else.
fn whole_field(text: &str) -> Option<&str> {
    let name = text.strip_prefix('{')?.strip_suffix('}')?;
    is_field_name(name).then_some(name)
}

/// Whether `text` can be one segment of an HTTP path.
fn fits_in_path(text: &str) -> bool {
    !matches!(text, "." | "..") && !text.contains(['/', '\\', '%'])
}

fn is_control(c: char) -> bool {
    c < '\u{20}' || c == '\u{7f}'
}

/// Whether `text` is one whole input, or fixed text without braces.
fn is_whole_or_fixed(text: &str) -> bool {
    whole_field(text).is_some() || !text.contains(['{', '}'])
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
    /// Whether a caller may use `value` in a call.
    ///
    /// Empty values, values that start with a dash and control characters are
    /// refused here, whatever the pattern says, so no pattern can allow a flag.
    pub fn accepts(&self, value: &str) -> bool {
        let is_unsafe = value.is_empty() || value.starts_with('-') || value.chars().any(is_control);
        if is_unsafe {
            return false;
        }
        match (&self.pattern, &self.r#enum) {
            (Some(pattern), None) => is_like(pattern, value),
            (None, Some(values)) => values.iter().any(|v| v == value),
            _ => false,
        }
    }

    /// Whether a caller may use `value` as a segment of an HTTP path. Encoding
    /// alone is not enough here: servers and proxies may decode a path before
    /// they split it.
    pub fn accepts_in_path(&self, value: &str) -> bool {
        self.accepts(value) && fits_in_path(value)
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

/// The method of an HTTP request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
#[non_exhaustive]
pub enum HttpMethod {
    /// `GET`. Has no body.
    Get,
    /// `POST`.
    Post,
    /// `PUT`.
    Put,
    /// `PATCH`.
    Patch,
    /// `DELETE`. Has no body.
    Delete,
}

/// The request an operation of an `http` tool makes. There is no field for a
/// host or a header: both belong to the consumer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
pub struct HttpCall {
    /// The method.
    pub method: HttpMethod,
    /// An absolute path. A segment is fixed text or one `{field}`.
    pub path: String,
    /// Query parameters by name. A value is fixed text or one `{field}`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub query: Option<BTreeMap<String, String>>,
    /// The members of a JSON object, sent as the body. A value is fixed text
    /// or one `{field}`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub json: Option<BTreeMap<String, String>>,
}

impl HttpCall {
    /// The inputs that fill a segment of the path.
    fn path_fields(&self) -> impl Iterator<Item = &str> {
        self.path.split('/').filter_map(whole_field)
    }

    fn values(&self) -> impl Iterator<Item = &String> {
        self.query
            .iter()
            .chain(&self.json)
            .flat_map(BTreeMap::values)
    }

    /// Every input the request names, also where it may not stand: that is
    /// reported as its own problem.
    fn fields(&self) -> BTreeSet<String> {
        std::iter::once(&self.path)
            .chain(self.values())
            .flat_map(|text| fields(text))
            .collect()
    }

    /// Whether the path is absolute, has no empty segment (`//host` would name
    /// a host) and holds nothing that ends or leaves it.
    fn has_plain_path(&self) -> bool {
        let Some(path) = self.path.strip_prefix('/') else {
            return false;
        };
        let path = path.strip_suffix('/').unwrap_or(path);
        self.path == "/"
            || path.split('/').all(|segment| {
                whole_field(segment).is_some()
                    || (is_like(r"[A-Za-z0-9._~!$&'()*+,;=:@\-]+", segment)
                        && fits_in_path(segment))
            })
    }

    fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        if !self.has_plain_path() {
            found.push(format!(
                "http.path '{}' must start with one / and hold only plain segments, each fixed or one whole {{field}}",
                self.path
            ));
        }
        for name in self.query.iter().chain(&self.json).flat_map(BTreeMap::keys) {
            if name.is_empty() || name.contains(|c: char| matches!(c, '{' | '}') || is_control(c)) {
                found.push(format!("http name '{name}' must be fixed text"));
            }
        }
        for value in self.values() {
            if !is_whole_or_fixed(value) {
                found.push(format!(
                    "http value '{value}' must be fixed text or one whole {{field}}"
                ));
            }
        }
        if self.json.is_some() && matches!(self.method, HttpMethod::Get | HttpMethod::Delete) {
            found.push("http.json needs the method POST, PUT or PATCH".to_string());
        }
        found
    }
}

/// One thing a tool can do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[non_exhaustive]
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
    /// an input. Only, and always, for `protocol: subprocess`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub argv: Option<Vec<String>>,
    /// The request to make. Only, and always, for `protocol: http`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub http: Option<HttpCall>,
    /// The inputs.
    pub input: OperationInput,
    /// What it can change.
    pub effects: Effects,
    /// Whether the program may also return files (section 5.5). Only for
    /// `protocol: subprocess`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub returns_files: bool,
}

impl Operation {
    fn problems(&self) -> Vec<String> {
        let mut found = Vec::new();
        if !is_slug(&self.name) {
            found.push("the name must be lowercase words joined by hyphens".to_string());
        }
        if self.argv.as_ref().is_some_and(Vec::is_empty) {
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
        for part in self.argv.iter().flatten() {
            // "--name={field}" is fine: the option is fixed and only its value varies.
            let option = part.split_once('=').map_or(part.as_str(), |(name, _)| name);
            if part.starts_with('-') && !fields(part).is_empty() && option.contains('{') {
                found.push(format!("argv '{part}' lets an input choose the option"));
            }
        }
        let mut used: BTreeSet<String> = self
            .argv
            .iter()
            .flatten()
            .flat_map(|part| fields(part))
            .collect();
        if let Some(http) = &self.http {
            found.extend(http.problems());
            used.extend(http.fields());
            for name in http.path_fields() {
                let values = self
                    .input
                    .properties
                    .get(name)
                    .and_then(|i| i.r#enum.as_ref());
                if values.is_some_and(|values| values.iter().any(|value| !fits_in_path(value))) {
                    found.push(format!(
                        "input '{name}' has a value that http.path cannot hold"
                    ));
                }
            }
        }
        let required: BTreeSet<String> = self.input.required.iter().cloned().collect();
        let declared: BTreeSet<String> = self.input.properties.keys().cloned().collect();
        if used.is_empty() || used != required || used != declared {
            found.push(
                "the fields in argv or http, input.required and input.properties must be the same, and at least one"
                    .to_string(),
            );
        }
        found
            .into_iter()
            .map(|why| format!("operation '{}': {why}", self.name))
            .collect()
    }
}

/// What an exit code or an HTTP status says about the work.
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

/// When a caller may repeat a call that ended with an exit code or a status.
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

/// The meaning of one HTTP status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HttpStatus {
    /// The status, within [`HTTP_STATUS`]. Unique in the contract.
    pub status: u16,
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

/// The program or API a contract was written against.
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
#[non_exhaustive]
pub struct ToolContract {
    /// A dotted name, for example `example.build-service`.
    pub id: String,
    /// The contract's own version, `major.minor.patch`.
    pub version: String,
    /// The program or API it was written against.
    pub implementation: Implementation,
    /// The credential it needs, by name. An `http` tool always has one: it
    /// also names the API whose host the consumer knows.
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
    /// At least one. Only, and always, for `protocol: subprocess`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub exit_codes: Option<Vec<ExitCode>>,
    /// At least one. Only, and always, for `protocol: http`.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_rejecting_null"
    )]
    pub statuses: Option<Vec<HttpStatus>>,
}

impl ToolContract {
    /// A field that a tool with this `protocol` needs and this contract lacks.
    pub(crate) fn missing(&self, protocol: ToolProtocol) -> Option<&'static str> {
        let (credential, results, call): (_, _, fn(&Operation) -> bool) = match protocol {
            ToolProtocol::Http => (
                self.credential.is_none().then_some("contract.credential"),
                self.statuses.is_none().then_some("contract.statuses"),
                |operation| operation.http.is_none(),
            ),
            ToolProtocol::McpStdio | ToolProtocol::Subprocess => (
                None,
                self.exit_codes.is_none().then_some("contract.exit_codes"),
                |operation| operation.argv.is_none(),
            ),
        };
        let call = self.operations.iter().any(call).then_some(match protocol {
            ToolProtocol::Http => "http of an operation",
            ToolProtocol::McpStdio | ToolProtocol::Subprocess => "argv of an operation",
        });
        credential.or(results).or(call)
    }

    /// The fields that only a tool with another `protocol` may have.
    pub(crate) fn misplaced(&self, protocol: ToolProtocol) -> Vec<String> {
        let any = |has: fn(&Operation) -> bool| self.operations.iter().any(has);
        let fields = if protocol == ToolProtocol::Http {
            vec![
                ("exit_codes", self.exit_codes.is_some()),
                ("argv", any(|operation| operation.argv.is_some())),
                ("returns_files", any(|operation| operation.returns_files)),
            ]
        } else {
            vec![
                ("statuses", self.statuses.is_some()),
                ("http", any(|operation| operation.http.is_some())),
            ]
        };
        fields
            .into_iter()
            .filter(|(_, is_there)| *is_there)
            .map(|(name, _)| format!("{name} is not for this protocol"))
            .collect()
    }

    /// Every rule of sections 5.3 and 5.4 this contract breaks, except which
    /// fields its tool's protocol allows.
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
            self.exit_codes.as_ref().is_some_and(Vec::is_empty),
            "exit_codes must hold at least one",
        );
        let names: BTreeSet<&str> = self.operations.iter().map(|o| o.name.as_str()).collect();
        refuse(
            names.len() != self.operations.len(),
            "an operation name is used twice",
        );
        let exit_codes = self.exit_codes.as_deref().unwrap_or_default();
        let codes: BTreeSet<u8> = exit_codes.iter().map(|c| c.code).collect();
        refuse(
            codes.len() != exit_codes.len(),
            "an exit code is used twice",
        );
        refuse(
            self.statuses.as_ref().is_some_and(Vec::is_empty),
            "statuses must hold at least one",
        );
        let statuses = self.statuses.as_deref().unwrap_or_default();
        let known: BTreeSet<u16> = statuses.iter().map(|s| s.status).collect();
        refuse(known.len() != statuses.len(), "a status is used twice");
        refuse(
            known.iter().any(|status| !HTTP_STATUS.contains(status)),
            "a status must be from 200 to 599",
        );
        found.extend(self.operations.iter().flat_map(Operation::problems));
        found
    }
}
