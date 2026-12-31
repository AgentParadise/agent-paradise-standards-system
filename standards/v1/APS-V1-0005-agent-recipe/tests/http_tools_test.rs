//! HTTP tools (spec section 5.4) and tools that return files (section 5.5).
//!
//! As in `hooks_test.rs`, each case changes one thing in a valid file, and both
//! the Rust rules and the shipped JSON Schema judge it. The schema gets what
//! this crate's YAML reader made of the file. So these tests show that the two
//! sets of rules agree, and not that another YAML reader sees the same values.

use agent_recipe::contract::{InputValue, Place, ToolInput};
use agent_recipe::{ToolManifest, ToolProtocol, load_recipe_dir, validate_recipe_dir};
use serde_json::json;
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

fn tickets() -> String {
    fs::read_to_string(package(
        "examples/valid/ticket-desk/tools/tickets/tool.yaml",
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

fn input(yaml: &str) -> ToolInput {
    serde_yaml::from_str(yaml).unwrap()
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
        (with("args: []"), MANIFEST, true),
        (with("args: null"), MALFORMED, true),
    ]);
}

#[test]
fn a_program_may_have_empty_args() {
    let tool = page_shots();
    let with = |line: &str| change(&tool, "protocol:", &format!("{line}\nprotocol:"));
    assert_accepted(&[with("args: []"), with("args: [x]")]);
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
    let anything = input("{type: string, pattern: '.*'}");
    let accepts = |value, place| anything.accepts_at(InputValue::Text(value), place);
    for value in ["..a", "a b", "é", "a?b#c", "42", "-a"] {
        assert!(accepts(value, Place::Path), "{value:?}");
    }
    for value in [".", "..", "a/b", r"a\b", "%2e%2e", "50%"] {
        assert!(accepts(value, Place::Query), "{value:?}");
        assert!(accepts(value, Place::Json), "{value:?}");
        assert!(!accepts(value, Place::Path), "{value:?}");
    }
    let digits = input("{type: string, pattern: '[0-9]+'}");
    assert!(!digits.accepts_at(InputValue::Text("a"), Place::Path));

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
fn a_leading_dash_is_only_a_danger_in_argv() {
    let anything = input("{type: string, pattern: '.*'}");
    let listed = input("{type: string, enum: [-a]}");
    for place in [Place::Path, Place::Query, Place::Json] {
        assert!(anything.accepts_at(InputValue::Text("-a"), place));
        assert!(listed.accepts_at(InputValue::Text("-a"), place));
        for value in ["", "a\nb", "a\tb", "a\u{0}", "a\u{1f}", "a\u{7f}"] {
            assert!(!anything.accepts_at(InputValue::Text(value), place));
        }
        for value in [" ", "\u{80}", "\u{85}", "\u{9f}", "\u{a0}"] {
            assert!(anything.accepts_at(InputValue::Text(value), place));
        }
    }
    for refused in [&anything, &listed] {
        assert!(!refused.accepts("-a"));
        assert!(!refused.accepts_at(InputValue::Text("-a"), Place::Argv));
    }

    let http = tickets();
    let program = page_shots();
    let in_http = |to: &str| change(&http, "enum: [web, api]", to);
    let in_argv = |to: &str| change(&program, "pattern: \"[a-z0-9-]{1,64}\"", to);
    assert_accepted(&[in_http("enum: [-web, --api]"), in_argv("enum: [a-b]")]);
    assert_refused(&[
        (in_http("enum: [\"\"]"), CONTRACT, true),
        (in_http("enum: []"), CONTRACT, true),
        (in_http("enum: [\"a\\nb\"]"), CONTRACT, true),
        (in_argv("enum: [-a]"), CONTRACT, true),
    ]);
}

#[test]
fn integers() {
    let tool = tickets();
    let range = |to: &str| change(&tool, "minimum: -1, maximum: 5", to);
    assert_accepted(&[
        range("minimum: 5, maximum: 5"),
        range("minimum: -9007199254740991, maximum: 9007199254740991"),
    ]);
    assert_refused(&[
        (range("minimum: 1"), CONTRACT, true),
        (range("maximum: 1"), CONTRACT, true),
        (range("description: any"), CONTRACT, true),
        (range("minimum: 2, maximum: 1"), CONTRACT, false),
        (
            range("minimum: -9007199254740992, maximum: 5"),
            CONTRACT,
            true,
        ),
        (
            range("minimum: 0, maximum: 9007199254740992"),
            CONTRACT,
            true,
        ),
        (range("minimum: 0.5, maximum: 5"), MALFORMED, true),
        (range("minimum: null, maximum: 5"), MALFORMED, true),
        (range("minimum: 0, maximum: 5, pattern: a"), CONTRACT, true),
        (range("minimum: 0, maximum: 5, enum: [a]"), CONTRACT, true),
        (
            range("minimum: 0, maximum: 5, max_length: 1"),
            CONTRACT,
            true,
        ),
    ]);

    let number = input("{type: integer, minimum: -1, maximum: 5}");
    for place in [Place::Path, Place::Query, Place::Json] {
        assert!(number.accepts_at(InputValue::Integer(-1), place));
        assert!(number.accepts_at(InputValue::Integer(5), place));
        assert!(!number.accepts_at(InputValue::Integer(-2), place));
        assert!(!number.accepts_at(InputValue::Integer(6), place));
        // A caller does not guess: text is not a number.
        assert!(!number.accepts_at(InputValue::Text("5"), place));
        assert!(!number.accepts_at(InputValue::Boolean(true), place));
    }
    assert!(!number.accepts_at(InputValue::Integer(1), Place::Argv));
    assert!(!number.accepts("1"));
}

#[test]
fn booleans() {
    let tool = tickets();
    let boolean = |to: &str| change(&tool, "closed: {type: boolean}", to);
    assert_refused(&[
        (
            boolean("closed: {type: boolean, enum: [\"true\"]}"),
            CONTRACT,
            true,
        ),
        (
            boolean("closed: {type: boolean, pattern: a}"),
            CONTRACT,
            true,
        ),
        (
            boolean("closed: {type: boolean, max_length: 5}"),
            CONTRACT,
            true,
        ),
        (
            boolean("closed: {type: boolean, minimum: 0}"),
            CONTRACT,
            true,
        ),
        (
            boolean("closed: {type: boolean, maximum: 1}"),
            CONTRACT,
            true,
        ),
        (boolean("closed: {type: number}"), MALFORMED, true),
        (
            change(
                &tool,
                "board: {type: string, enum: [web, api]}",
                "board: {type: boolean}",
            ),
            CONTRACT,
            false,
        ),
    ]);
    let yes = input("{type: boolean}");
    assert!(yes.accepts_at(InputValue::Boolean(true), Place::Query));
    assert!(yes.accepts_at(InputValue::Boolean(false), Place::Json));
    assert!(!yes.accepts_at(InputValue::Boolean(true), Place::Path));
    assert!(!yes.accepts_at(InputValue::Boolean(true), Place::Argv));
    assert!(!yes.accepts_at(InputValue::Text("true"), Place::Json));
}

#[test]
fn free_text() {
    let tool = tickets();
    let body = |to: &str| change(&tool, "body: {type: string, max_length: 20000}", to);
    let board = |to: &str| change(&tool, "board: {type: string, enum: [web, api]}", to);
    let page = |to: &str| {
        change(
            &tool,
            "page: {type: integer, minimum: 1, maximum: 1000}",
            to,
        )
    };
    assert_accepted(&[
        body("body: {type: string, max_length: 1}"),
        body("body: {type: string, max_length: 100000}"),
    ]);
    assert_refused(&[
        (body("body: {type: string, max_length: 0}"), CONTRACT, true),
        (
            body("body: {type: string, max_length: 100001}"),
            CONTRACT,
            true,
        ),
        (
            body("body: {type: string, max_length: -1}"),
            MALFORMED,
            true,
        ),
        (
            body("body: {type: string, max_length: null}"),
            MALFORMED,
            true,
        ),
        (body("body: {type: string}"), CONTRACT, true),
        (
            body("body: {type: string, max_length: 9, enum: [a]}"),
            CONTRACT,
            true,
        ),
        (
            body("body: {type: string, max_length: 9, pattern: a}"),
            CONTRACT,
            true,
        ),
        (
            body("body: {type: string, max_length: 9, minimum: 1}"),
            CONTRACT,
            true,
        ),
        (
            board("board: {type: string, max_length: 9}"),
            CONTRACT,
            false,
        ),
        (page("page: {type: string, max_length: 9}"), CONTRACT, false),
    ]);

    let text = input("{type: string, max_length: 3}");
    let accepts = |value, place| text.accepts_at(InputValue::Text(value), place);
    for value in ["-", "a\nb", "\t", "äöü", "😀😀😀"] {
        assert!(accepts(value, Place::Json), "{value:?}");
    }
    for value in ["", "abcd", "a\r\n", "\u{0}", "\u{1b}", "\u{7f}"] {
        assert!(!accepts(value, Place::Json), "{value:?}");
    }
    for place in [Place::Argv, Place::Path, Place::Query] {
        assert!(!accepts("a", place), "{place:?}");
    }
}

#[test]
fn json_bodies() {
    let tool = tickets();
    let weight = |to: &str| change(&tool, "weight: 1.5", &format!("weight: {to}"));
    assert_accepted(
        &[
            "0",
            "-1",
            "1e3",
            "9007199254740991",
            "-9007199254740991",
            "0.1",
            "1e300",
            "-1.7976931348623157e308",
            "9007199254740992.0",
            "true",
            "null",
            "\"\"",
            "[]",
            "{}",
            "[[[[[[1]]]]]]",
            "{a: {b: {c: {d: {e: {f: 1}}}}}}",
            "[\"{title}\", {again: \"{notify}\"}]",
        ]
        .map(weight),
    );
    // `json` and `settings` are the first two levels.
    assert_refused(
        &[
            "[[[[[[[1]]]]]]]",
            "[[[[[[{}]]]]]]",
            "{a: {b: {c: {d: {e: {f: []}}}}}}",
        ]
        .map(|to| (weight(to), CONTRACT, false)),
    );
    assert_refused(&[
        (weight("\"x {title}\""), CONTRACT, true),
        (weight("[\"x {title}\"]"), CONTRACT, true),
        (weight("{a: [\"{\"]}"), CONTRACT, true),
        (weight("{\"{title}\": 1}"), CONTRACT, true),
        (weight("[{\"\": 1}]"), CONTRACT, true),
        (weight("[\"{who}\"]"), CONTRACT, false),
        // Not every JSON reader keeps these.
        (weight("9007199254740992"), CONTRACT, false),
        (weight("-9007199254740992"), CONTRACT, false),
        (weight("[18446744073709551615]"), CONTRACT, false),
        // YAML has these numbers and JSON does not.
        (weight(".nan"), CONTRACT, false),
        (weight("[-.inf]"), CONTRACT, false),
    ]);
    // The YAML reader itself has no larger integer, up to 2^128. From there on
    // it reads a number with an exponent, as the spec says.
    assert_eq!(codes(&weight("18446744073709551616")), [MALFORMED]);
    assert_accepted(&[weight(&format!("1{}", "0".repeat(39)))]);
    // Only the body is JSON: a query value stays a text.
    assert_refused(&[
        (change(&tool, "\"{closed}\"", "true"), MALFORMED, true),
        (change(&tool, "\"{closed}\"", "[a]"), MALFORMED, true),
    ]);
    // The top level stays an object.
    let http = issues();
    let json = |to: &str| change(&http, "json: {body: \"{text}\"}", to);
    assert_refused(&[
        (json("json: [\"{text}\"]"), MALFORMED, true),
        (json("json: \"{text}\""), MALFORMED, true),
    ]);
}

/// Spec section 5.4, "How values are read".
#[test]
fn plain_scalars() {
    let read = |scalar: &str| {
        let tool = change(&tickets(), "weight: 1.5", &format!("weight: {scalar}"));
        let tool: ToolManifest = serde_yaml::from_str(&tool).unwrap();
        let create = tool.contract.unwrap().operations.remove(2);
        let body = serde_json::to_value(create.http.unwrap().json).unwrap();
        body["settings"]["weight"].clone()
    };
    for (scalar, value) in [
        ("true", json!(true)),
        ("True", json!(true)),
        ("TRUE", json!(true)),
        ("false", json!(false)),
        ("False", json!(false)),
        ("FALSE", json!(false)),
        ("null", json!(null)),
        ("Null", json!(null)),
        ("~", json!(null)),
        ("", json!(null)),
        ("12", json!(12)),
        ("+12", json!(12)),
        ("0o17", json!(15)),
        ("0x1F", json!(31)),
        (".5", json!(0.5)),
        ("5.", json!(5.0)),
        ("1e3", json!(1000.0)),
        ("1.5E-1", json!(0.15)),
    ] {
        assert_eq!(read(scalar), value, "{scalar}");
        for quote in ["'", "\""] {
            let quoted = format!("{quote}{scalar}{quote}");
            assert_eq!(read(&quoted), json!(scalar), "{quoted}");
        }
    }
    // Text without quotes too.
    for text in [
        "yes",
        "no",
        "on",
        "off",
        "Yes",
        "NO",
        "y",
        "n",
        "tRUE",
        "1_000",
        "12:30:45",
        "2026-01-31",
        "0o8",
        "inf",
        "nan",
    ] {
        assert_eq!(read(text), json!(text), "{text}");
    }
    // Where this loader leaves the Core Schema. The spec forbids the author of an http tool to
    // write these, since the loader cannot tell them from quoted text.
    for (scalar, value) in [
        ("0123", json!("0123")),
        ("1e400", json!("1e400")),
        ("0b11", json!(3)),
        ("-0x1", json!(-1)),
        ("-0o7", json!(-7)),
    ] {
        assert_eq!(read(scalar), value, "{scalar}");
    }
}

/// A JSON Schema judges the value, and 1.0 is 1. Rust also sees how it was
/// written.
#[test]
fn an_integer_field_is_a_yaml_integer() {
    let http = tickets();
    let program = page_shots();
    let mut refused = Vec::new();
    for (tool, from, to) in [
        (&http, "minimum: -1", ["minimum: -1.0", "minimum: -1e0"]),
        (&http, "maximum: 5", ["maximum: 5.0", "maximum: 5e0"]),
        (
            &http,
            "max_length: 20000",
            ["max_length: 2.0", "max_length: 2e4"],
        ),
        (&http, "status: 404", ["status: 404.0", "status: 4.04e2"]),
        (
            &http,
            "timeout_s: 30",
            ["timeout_s: 30.0", "timeout_s: 3e1"],
        ),
        (&program, "code: 1", ["code: 1.0", "code: 1e0"]),
    ] {
        refused.extend(to.map(|to| (change(tool, from, to), MALFORMED, false)));
    }
    assert_refused(&refused);
}

#[test]
fn only_a_request_may_have_no_inputs() {
    let http = tickets();
    let none = "input: {type: object, additionalProperties: false, required: [], properties: {}}";
    let empty = |to: &str| change(&http, none, to);
    assert_refused(&[
        (
            empty(
                "input: {type: object, additionalProperties: false, required: [a], properties: {}}",
            ),
            CONTRACT,
            false,
        ),
        (
            empty(
                "input: {type: object, additionalProperties: false, required: [], properties: null}",
            ),
            MALFORMED,
            true,
        ),
        (
            empty(
                "input: {type: object, additionalProperties: false, required: null, properties: {}}",
            ),
            MALFORMED,
            true,
        ),
        (empty("description: none"), MALFORMED, true),
    ]);

    let program = page_shots();
    let start = program.find("      input:").unwrap();
    let end = program.find("      effects:").unwrap();
    let mut without = program.clone();
    without.replace_range(start..end, &format!("      {none}\n"));
    let without = change(&without, ", \"--page={page}\"", "");
    assert_refused(&[(without, CONTRACT, true)]);
}

#[test]
fn a_program_gets_only_bounded_strings() {
    let tool = page_shots();
    let page = |to: &str| change(&tool, "{type: string, pattern: \"[a-z0-9-]{1,64}\"}", to);
    assert_refused(
        &[
            "{type: integer, minimum: 1, maximum: 2}",
            "{type: boolean}",
            "{type: string, max_length: 5}",
            "{type: string, pattern: a, max_length: 5}",
            "{type: string, pattern: a, minimum: 5}",
        ]
        .map(|to| (page(to), CONTRACT, true)),
    );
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
fn the_examples_survive_a_round_trip() {
    let schema = schema();
    for (example, name, protocol) in [
        ("issue-triager", "issues", ToolProtocol::Http),
        ("ticket-desk", "tickets", ToolProtocol::Http),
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
