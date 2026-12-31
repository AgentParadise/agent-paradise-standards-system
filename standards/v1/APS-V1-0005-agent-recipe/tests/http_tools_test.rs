//! HTTP tools (spec section 5.4) and tools that return files (section 5.5).
//!
//! As in `hooks_test.rs`, each case changes one thing in a valid file, and both
//! the Rust rules and the shipped JSON Schema judge it.

use agent_recipe::contract::ToolInput;
use agent_recipe::{ToolManifest, ToolProtocol, load_recipe_dir, validate_recipe_dir};
use std::fs;
use std::path::{Path, PathBuf};

const MALFORMED: &str = "RECIPE_MALFORMED_TOOL_MANIFEST";
const MANIFEST: &str = "RECIPE_INVALID_TOOL_MANIFEST";
const CONTRACT: &str = "RECIPE_INVALID_TOOL_CONTRACT";

fn package(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn issues() -> String {
    fs::read_to_string(package(
        "examples/valid/issue-triager/tools/issues/tool.yaml",
    ))
    .unwrap()
}

fn page_shots() -> String {
    fs::read_to_string(package(
        "examples/valid/page-reviewer/tools/page-shots/tool.yaml",
    ))
    .unwrap()
}

fn write_recipe(root: &Path, tool: &str) {
    for (file, text) in [
        (
            "recipe.yaml",
            "name: r\nversion: 0.1.0\ndefault_agent: main\n",
        ),
        ("agents/main.yaml", "name: main\n"),
        ("tools/it/tool.yaml", tool),
    ] {
        let path = root.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

fn codes(tool: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    write_recipe(dir.path(), tool);
    validate_recipe_dir(dir.path())
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

fn schema() -> jsonschema::Validator {
    let text = fs::read_to_string(package("schemas/tool-manifest.schema.json")).unwrap();
    jsonschema::validator_for(&serde_json::from_str(&text).unwrap()).unwrap()
}

fn schema_accepts(schema: &jsonschema::Validator, yaml: &str) -> bool {
    let value: serde_yaml::Value = serde_yaml::from_str(yaml).unwrap();
    schema.is_valid(&serde_json::to_value(value).unwrap())
}

/// Replace `from`, which must be there exactly once.
fn change(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from:?} must occur once");
    text.replacen(from, to, 1)
}

/// Everything from `from` on is replaced.
fn change_rest(text: &str, from: &str, to: &str) -> String {
    format!("{}{to}", text.split_once(from).unwrap().0)
}

/// The tool, the only code it must get, and whether the schema refuses it too.
fn assert_refused(cases: &[(String, &str, bool)]) {
    let schema = schema();
    for (tool, code, in_schema) in cases {
        assert_eq!(codes(tool), [*code], "{tool}");
        assert_eq!(schema_accepts(&schema, tool), !in_schema, "schema: {tool}");
    }
}

fn assert_accepted(tools: &[String]) {
    let schema = schema();
    for tool in tools {
        assert!(codes(tool).is_empty(), "{:?}: {tool}", codes(tool));
        assert!(schema_accepts(&schema, tool), "schema: {tool}");
    }
}

#[test]
fn an_http_tool_has_no_program() {
    let tool = issues();
    let with = |line: &str| change(&tool, "protocol: http", &format!("{line}\nprotocol: http"));
    assert_refused(&[
        (with("command: curl"), MANIFEST, true),
        (with("command: \"\""), MANIFEST, true),
        (with("args: [x]"), MANIFEST, true),
    ]);
}

#[test]
fn an_http_tool_needs_its_whole_contract() {
    let tool = issues();
    assert_refused(&[
        (change_rest(&tool, "contract:", ""), MALFORMED, true),
        (change_rest(&tool, "  statuses:", ""), MALFORMED, true),
        (
            change_rest(&tool, "  statuses:", "  statuses: []\n"),
            CONTRACT,
            true,
        ),
        (
            change(
                &tool,
                "  credential: {ref: issues, delivery: proxy-injected}\n",
                "",
            ),
            MALFORMED,
            true,
        ),
        (
            change(
                &tool,
                "      http:\n        method: POST\n        path: \"/v1/issues/{id}/comments\"\n        json: {body: \"{text}\"}\n",
                "",
            ),
            MALFORMED,
            true,
        ),
    ]);
}

#[test]
fn a_program_still_needs_its_fields() {
    let tool = page_shots();
    assert_refused(&[
        (change(&tool, "command: page-shots\n", ""), MALFORMED, true),
        (
            change(&tool, "command: page-shots", "command: null"),
            MALFORMED,
            true,
        ),
        (
            change(&tool, "      argv: [shoot, \"--page={page}\"]\n", ""),
            MALFORMED,
            true,
        ),
        (change_rest(&tool, "  exit_codes:", ""), MALFORMED, true),
    ]);
}

#[test]
fn a_field_of_the_other_protocol_is_refused() {
    let http = issues();
    let program = page_shots();
    assert_refused(&[
        (
            change(
                &http,
                "  statuses:\n",
                "  exit_codes: [{code: 0, class: pass, retry: never}]\n  statuses:\n",
            ),
            CONTRACT,
            true,
        ),
        (
            change(
                &http,
                "      effects: mutating",
                "      argv: [\"{id}\", \"{text}\"]\n      effects: mutating",
            ),
            CONTRACT,
            true,
        ),
        (
            change(
                &http,
                "effects: mutating",
                "effects: mutating\n      returns_files: true",
            ),
            CONTRACT,
            true,
        ),
        (
            change(
                &program,
                "  exit_codes:\n",
                "  statuses: [{status: 200, class: pass, retry: never}]\n  exit_codes:\n",
            ),
            CONTRACT,
            true,
        ),
        (
            change(
                &program,
                "      effects:",
                "      http: {method: GET, path: \"/{page}\"}\n      effects:",
            ),
            CONTRACT,
            true,
        ),
    ]);
}

#[test]
fn a_request_names_no_host_and_no_header() {
    let tool = issues();
    let with = |line: &str| {
        change(
            &tool,
            "path: /v1/issues\n",
            &format!("path: /v1/issues\n        {line}\n"),
        )
    };
    let path = |path: &str| change(&tool, "path: /v1/issues\n", &format!("path: '{path}'\n"));
    assert_refused(&[
        (with("url: https://api.example.com"), MALFORMED, true),
        (with("host: api.example.com"), MALFORMED, true),
        (with("headers: {Accept: text/plain}"), MALFORMED, true),
        (path("https://api.example.com/v1"), CONTRACT, true),
        (path("//api.example.com/v1"), CONTRACT, true),
        (path(""), CONTRACT, true),
    ]);
}

#[test]
fn paths() {
    let tool = issues();
    let path = |path: &str| change(&tool, "\"/v1/issues/{id}/comments\"", &format!("'{path}'"));
    let refused: Vec<_> = [
        "v1/{id}",
        "/v1//{id}",
        "/{id}//",
        "/v1/./{id}",
        "/v1/../{id}",
        "/{id}/..",
        "/v1/issue-{id}",
        "/v1/{id}{id}",
        "/{id}/{Id}",
        "/{id}/{",
        "/{id}?all=1",
        "/{id}#top",
        "/{id}/%2e%2e",
        r"/{id}/a\b",
        "/{id}/a b",
        "/{id}/é",
    ]
    .iter()
    .map(|p| (path(p), CONTRACT, true))
    .collect();
    assert_refused(&refused);
    assert_accepted(
        &[
            "/{id}",
            "/{id}/",
            "/v1/{id}/{id}",
            "/v1/{id}/..a",
            "/v1/items:search/@me/{id}/a-b_c~d.json",
        ]
        .map(path),
    );
}

#[test]
fn the_root_is_a_path() {
    let tool = issues();
    assert_accepted(&[change(&tool, "path: /v1/issues\n", "path: /\n")]);
}

#[test]
fn a_value_is_one_whole_input_or_fixed_text() {
    let tool = issues();
    let query = |to: &str| change(&tool, "state: open", to);
    let json = |to: &str| change(&tool, "{body: \"{text}\"}", to);
    assert_refused(&[
        (query("state: \"is {text}\""), CONTRACT, true),
        (query("state: \"{text}{limit}\""), CONTRACT, true),
        (query("state: \"{Text}\""), CONTRACT, true),
        (query("state: \"a}\""), CONTRACT, true),
        (query("\"{text}\": open"), CONTRACT, true),
        (query("\"\": open"), CONTRACT, true),
        (query("\"a\\nb\": open"), CONTRACT, true),
        (query("state: 1"), MALFORMED, true),
        (query("state: null"), MALFORMED, true),
        (json("{body: \"Note: {text}\"}"), CONTRACT, true),
        (json("{body: \"{text}\", \"{id}\": x}"), CONTRACT, true),
        (json("{body: \"{text}\", n: 1}"), MALFORMED, true),
        (json("{body: {inner: \"{text}\"}}"), MALFORMED, true),
        (json("null"), MALFORMED, true),
        // An input nobody uses, and a use of an input nobody declares.
        (json("{body: x}"), CONTRACT, false),
        (json("{body: \"{text}\", to: \"{who}\"}"), CONTRACT, false),
    ]);
    assert_accepted(&[
        query("\"filter[state]\": \"open & new\""),
        json("{body: \"{text}\", kind: \"\"}"),
    ]);
}

#[test]
fn methods() {
    let tool = issues();
    let method = |to: &str| change(&tool, "method: POST", &format!("method: {to}"));
    assert_refused(&[
        (method("GET"), CONTRACT, true),
        (method("DELETE"), CONTRACT, true),
        (method("post"), MALFORMED, true),
        (method("CONNECT"), MALFORMED, true),
    ]);
    assert_accepted(&["PUT", "PATCH"].map(method));
    assert_accepted(&[change(&tool, "method: GET", "method: DELETE")]);
}

#[test]
fn statuses() {
    let tool = issues();
    let status = |to: &str| change(&tool, "status: 429", &format!("status: {to}"));
    assert_refused(&[
        (status("199"), CONTRACT, true),
        (status("600"), CONTRACT, true),
        (status("200"), CONTRACT, false),
        (status("4xx"), MALFORMED, true),
        (status("70000"), MALFORMED, true),
    ]);
    assert_accepted(&["202", "599"].map(status));
}

#[test]
fn a_path_value_stays_in_its_segment() {
    let input = |pattern: &str| -> ToolInput {
        serde_yaml::from_str(&format!("{{type: string, pattern: '{pattern}'}}")).unwrap()
    };
    let anything = input(".*");
    for value in ["..a", "a b", "é", "a?b#c", "42"] {
        assert!(anything.accepts_in_path(value), "{value:?}");
    }
    for value in [".", "..", "a/b", r"a\b", "%2e%2e", "50%"] {
        assert!(anything.accepts(value), "{value:?}");
        assert!(!anything.accepts_in_path(value), "{value:?}");
    }
    for value in ["", "-a", "a\nb"] {
        assert!(!anything.accepts_in_path(value), "{value:?}");
    }
    assert!(!input("[0-9]+").accepts_in_path("a"));

    let tool = issues();
    let id = |value: &str| {
        change(
            &tool,
            "id: {type: string, pattern: \"[0-9]{1,10}\"}",
            &format!("id: {{type: string, enum: ['{value}']}}"),
        )
    };
    assert_refused(&["..", "a/b", r"a\b", "%41"].map(|value| (id(value), CONTRACT, false)));
    // Outside a path the same value is fine.
    assert_accepted(&[id("a"), change(&tool, "\"50\"", "\"a/b\"")]);
}

#[test]
fn returns_files_is_a_plain_yes_or_no() {
    let tool = page_shots();
    let returns = |to: &str| change(&tool, "returns_files: true", to);
    assert_refused(&[
        (returns("returns_files: null"), MALFORMED, true),
        (returns("returns_files: \"yes\""), MALFORMED, true),
    ]);
    assert_accepted(&[
        returns("returns_files: false"),
        returns("description: none"),
    ]);
    let read = |yaml: &str| {
        let tool: ToolManifest = serde_yaml::from_str(yaml).unwrap();
        tool.contract.unwrap().operations[0].returns_files
    };
    assert!(read(&tool));
    assert!(!read(&returns("description: none")));
}

#[test]
fn a_hook_cannot_run_an_http_tool() {
    let dir = tempfile::tempdir().unwrap();
    write_recipe(dir.path(), &issues());
    fs::create_dir(dir.path().join("hooks")).unwrap();
    fs::write(
        dir.path().join("hooks/hooks.yaml"),
        "schema: apss.recipe-hooks/v1
required_capabilities: [session_start_context]
hooks:
  - {id: a, event: session-start, run: {tool: it}, effect: context, on_failure: warn, timeout_ms: 50}
",
    )
    .unwrap();
    let found: Vec<String> = validate_recipe_dir(dir.path())
        .iter()
        .map(|d| d.code.clone())
        .collect();
    assert_eq!(found, ["RECIPE_HOOK_TOOL_UNRESOLVED"]);
}

#[test]
fn both_examples_survive_a_round_trip() {
    let schema = schema();
    for (example, name, protocol) in [
        ("issue-triager", "issues", ToolProtocol::Http),
        ("page-reviewer", "page-shots", ToolProtocol::Subprocess),
    ] {
        let recipe = load_recipe_dir(&package("examples/valid").join(example)).unwrap();
        let tool = &recipe.tools[name];
        assert_eq!(tool.protocol, protocol);
        let written = serde_yaml::to_string(tool).unwrap();
        assert_eq!(
            &serde_yaml::from_str::<ToolManifest>(&written).unwrap(),
            tool
        );
        assert!(schema_accepts(&schema, &written), "{written}");
    }
}

/// The conformance test asks for the declared code among others. These examples
/// show one mistake each, so they must get that code and no other.
#[test]
fn each_invalid_example_shows_one_mistake() {
    let mut seen = 0;
    for entry in fs::read_dir(package("examples/invalid")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        if !(name.starts_with("http-") || name.starts_with("subprocess-")) {
            continue;
        }
        let readme = fs::read_to_string(path.join("README.md")).unwrap();
        let expected = readme
            .lines()
            .next()
            .unwrap()
            .strip_prefix("# Expect: ")
            .unwrap();
        let found: Vec<String> = validate_recipe_dir(&path)
            .iter()
            .map(|d| d.code.clone())
            .collect();
        assert_eq!(found, [expected], "{name}");
        seen += 1;
    }
    assert!(seen > 0);
}
