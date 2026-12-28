//! Hooks (spec section 15) and tool contracts (section 5.3).
//!
//! Each case changes one thing in a valid file. Both the Rust rules and the
//! shipped JSON Schema judge it, so neither can drift from the other. A case
//! names the rule when a JSON Schema cannot express it.

use agent_recipe::contract::{InputType, ToolInput};
use agent_recipe::{Capability, HookManifest, load_recipe_dir, validate_recipe_dir};
use std::fs;
use std::path::{Path, PathBuf};

fn package(rel: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)
}

fn example(rel: &str) -> String {
    fs::read_to_string(package("examples/valid/hooked-builder").join(rel)).unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The error codes of the valid example after one file is replaced.
fn codes_with(rel: &str, content: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&package("examples/valid/hooked-builder"), dir.path());
    fs::write(dir.path().join(rel), content).unwrap();
    codes(dir.path())
}

fn codes(dir: &Path) -> Vec<String> {
    validate_recipe_dir(dir)
        .iter()
        .map(|d| d.code.clone())
        .collect()
}

fn schema_accepts(name: &str, yaml: &str) -> bool {
    let schema: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(package("schemas").join(name)).unwrap()).unwrap();
    // This reader refuses a duplicate key, which a schema would never see.
    let Ok(value) = serde_yaml::from_str::<serde_yaml::Value>(yaml) else {
        return false;
    };
    let instance = serde_json::to_value(value).unwrap();
    jsonschema::validator_for(&schema)
        .unwrap()
        .is_valid(&instance)
}

/// Replace `from`, which must be there exactly once.
fn change(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from:?} must occur once");
    text.replacen(from, to, 1)
}

const GUARD: &str = "schema: apss.recipe-hooks/v1
required_capabilities: [pre_tool_block, pre_tool_fail_closed]
hooks:
  - id: guard
    event: pre-tool
    match: {tools: [shell]}
    run: {tool: command-guard}
    effect: block
    on_failure: deny
    timeout_ms: 5000
";

const STOP: &str = "schema: apss.recipe-hooks/v1
required_capabilities: [stop_continue]
hooks:
  - id: gate
    event: stop
    run: {tool: advisor}
    effect: continue
    on_failure: warn
    timeout_ms: 5000
    max_continuations: 3
    verify_after_exit: true
";

#[test]
fn hook_rules_and_schema_agree() {
    const MALFORMED: &str = "RECIPE_MALFORMED_HOOKS";
    const INVALID: &str = "RECIPE_INVALID_HOOK";
    let refused = [
        (GUARD, "hooks/v1", "hooks/v2", MALFORMED),
        (GUARD, "pre_tool_block,", "mind_reading,", MALFORMED),
        (GUARD, "event: pre-tool", "event: pre-turn", MALFORMED),
        (GUARD, "[shell]", "[browser]", MALFORMED),
        (GUARD, "[shell]", "[]", INVALID),
        (GUARD, "[shell]", "[write, shell], paths: [a]", INVALID),
        (GUARD, "[shell]", "[write], paths: [\"\"]", INVALID),
        (GUARD, "    match: {tools: [shell]}\n", "", INVALID),
        (GUARD, "[shell]", "[write], paths: [/src/a]", INVALID),
        (GUARD, "[shell]", "[write], paths: [./a]", INVALID),
        (GUARD, "[shell]", "[write], paths: [a/../b]", INVALID),
        (GUARD, "[shell]", "[write], paths: [a/]", INVALID),
        (GUARD, "[shell]", "[write], paths: null", MALFORMED),
        (GUARD, "[shell]", "null", MALFORMED),
        (GUARD, "guard}", "guard, args: null}", MALFORMED),
        (GUARD, "{tools: [shell]}", "null", MALFORMED),
        (GUARD, "tool: command-guard", "command: rm", MALFORMED),
        (GUARD, "tool: command-guard", "tool: ../x", INVALID),
        (GUARD, "effect: block", "effect: context", INVALID),
        (GUARD, "effect: block", "effect: continue", INVALID),
        (GUARD, "event: pre-tool", "event: post-tool", INVALID),
        (GUARD, "event: pre-tool", "event: session-start", INVALID),
        (GUARD, "id: guard", "id: Guard", INVALID),
        (GUARD, "timeout_ms: 5000", "timeout_ms: 49", INVALID),
        (GUARD, "timeout_ms: 5000", "timeout_ms: 600001", INVALID),
        (GUARD, "timeout_ms: 5000", "timeout_ms: \"5000\"", MALFORMED),
        (
            GUARD,
            "timeout_ms: 5000",
            "timeout_ms: 50\n    max_continuations: 1",
            INVALID,
        ),
        (
            GUARD,
            "timeout_ms: 5000",
            "timeout_ms: 50\n    verify_after_exit: true",
            INVALID,
        ),
        (
            GUARD,
            "on_failure: deny",
            "on_failure: deny\n    on_failure: warn",
            MALFORMED,
        ),
        (
            GUARD,
            "timeout_ms: 5000",
            "timeout_ms: 50\n    retries: 1",
            MALFORMED,
        ),
        (
            STOP,
            "max_continuations: 3",
            "max_continuations: 0",
            INVALID,
        ),
        (
            STOP,
            "max_continuations: 3",
            "max_continuations: 11",
            INVALID,
        ),
        (STOP, "    max_continuations: 3\n", "", INVALID),
        (
            STOP,
            "verify_after_exit: true",
            "verify_after_exit: false",
            INVALID,
        ),
        (STOP, "    verify_after_exit: true\n", "", INVALID),
        (STOP, "on_failure: warn", "on_failure: deny", INVALID),
        (
            STOP,
            "event: stop",
            "event: stop\n    match: {tools: [shell]}",
            INVALID,
        ),
    ];
    for (file, from, to, code) in refused {
        let changed = change(file, from, to);
        let found = codes_with("hooks/hooks.yaml", &changed);
        assert!(found.contains(&code.to_string()), "{to:?}: {found:?}");
        assert!(
            !schema_accepts("recipe-hooks.schema.json", &changed),
            "{to:?}: the schema accepts what the validator refuses"
        );
    }

    let accepted = [
        (GUARD, "timeout_ms: 5000", "timeout_ms: 50"),
        (GUARD, "timeout_ms: 5000", "timeout_ms: 600000"),
        (GUARD, "[shell]", "[write, edit], paths: [\"**/*.rs\"]"),
        (GUARD, "[shell]", "[shell], paths: []"),
        (
            GUARD,
            "[shell]",
            "[write], paths: [.github/**, a/..b, \"*\"]",
        ),
        (GUARD, "[shell]", "[mcp, mcp]"),
        (STOP, "max_continuations: 3", "max_continuations: 10"),
    ];
    for (file, from, to) in accepted {
        let changed = change(file, from, to);
        let found = codes_with("hooks/hooks.yaml", &changed);
        assert!(found.is_empty(), "{to:?}: {found:?}");
        assert!(
            schema_accepts("recipe-hooks.schema.json", &changed),
            "{to:?}: the schema refuses what the validator accepts"
        );
    }
}

#[test]
fn hook_rules_no_schema_can_express() {
    let twice = format!("{GUARD}{}", GUARD.split_once("hooks:\n").unwrap().1);
    assert_eq!(
        codes_with("hooks/hooks.yaml", &twice),
        ["RECIPE_INVALID_HOOK"]
    );
    for (from, to, code) in [
        (
            "tool: command-guard",
            "tool: absent",
            "RECIPE_HOOK_TOOL_UNRESOLVED",
        ),
        (
            "[pre_tool_block, pre_tool_fail_closed]",
            "[pre_tool_block]",
            "RECIPE_HOOK_CAPABILITY_UNDECLARED",
        ),
        (
            "[pre_tool_block, pre_tool_fail_closed]",
            "[pre_tool_fail_closed]",
            "RECIPE_HOOK_CAPABILITY_UNDECLARED",
        ),
    ] {
        assert_eq!(
            codes_with("hooks/hooks.yaml", &change(GUARD, from, to)),
            [code],
            "{to}"
        );
    }
}

#[test]
fn a_hook_cannot_run_an_mcp_server() {
    let tool = change(
        &example("tools/command-guard/tool.yaml"),
        "protocol: subprocess",
        "protocol: mcp-stdio",
    );
    assert_eq!(
        codes_with("tools/command-guard/tool.yaml", &tool),
        ["RECIPE_HOOK_TOOL_UNRESOLVED"]
    );
}

#[test]
fn no_spelling_of_extra_paths_hides_hooks() {
    for entry in ["hooks", "hooks/", "./hooks", "hooks/hooks.yaml", "HOOKS"] {
        let manifest = format!("{}extra_paths: [\"{entry}\"]\n", example("recipe.yaml"));
        assert_eq!(
            codes_with("recipe.yaml", &manifest),
            ["RECIPE_HOOKS_IN_EXTRA_PATHS"],
            "{entry}"
        );
    }
    let manifest = format!("{}extra_paths: [webhooks]\n", example("recipe.yaml"));
    assert!(codes_with("recipe.yaml", &manifest).is_empty());
}

#[test]
fn extra_paths_names_root_entries_only() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&package("examples/valid/hooked-builder"), dir.path());
    let manifest = format!("{}extra_paths: [\".env\"]\n", example("recipe.yaml"));
    fs::write(dir.path().join("recipe.yaml"), manifest).unwrap();
    for inside in ["agents", "judges", "prompts", "evals", "evals/case"] {
        let folder = dir.path().join(inside);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(".env"), "TOKEN=x").unwrap();
        assert_eq!(
            codes(dir.path()),
            ["RECIPE_UNDECLARED_ROOT_ENTRY"],
            "{inside}"
        );
        fs::remove_file(folder.join(".env")).unwrap();
    }
}

#[test]
fn everything_under_tools_is_a_tool() {
    assert_eq!(
        codes_with("tools/.env", "TOKEN=x"),
        ["RECIPE_UNDECLARED_ROOT_ENTRY"]
    );
    let valid = example("tools/command-guard/tool.yaml");
    for (from, to) in [
        ("name: command-guard", "name: 123"),
        ("protocol:", "args: [1]\nprotocol:"),
        ("protocol:", "args: null\nprotocol:"),
        (
            "protocol: subprocess",
            "protocol: subprocess\nprotocol: subprocess",
        ),
    ] {
        let changed = change(&valid, from, to);
        assert_eq!(
            codes_with("tools/command-guard/tool.yaml", &changed),
            ["RECIPE_MALFORMED_TOOL_MANIFEST"],
            "{to}"
        );
        assert!(!schema_accepts("tool-manifest.schema.json", &changed));
    }
}

#[test]
fn ordinary_patterns_work() {
    let input = |pattern: &str| ToolInput {
        r#type: InputType::String,
        pattern: Some(pattern.to_string()),
        r#enum: None,
        description: None,
    };
    for (pattern, value) in [
        ("[0-9a-f]{40}", "0123456789abcdef0123456789abcdef01234567"),
        ("[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", "org/repo"),
        ("(?:a|b)+?c", "abc"),
        (r"[a-z0-9]+(\.[0-9]{1,3})*", "v1.20"),
        (r"[\-a]\/[\^b]", "a/^"),
        (r"[^\]\[]*", "x"),
        ("a{2,}?", "aaa"),
    ] {
        assert!(input(pattern).accepts(value), "{pattern}");
    }
}

#[test]
fn hooks_directory_holds_one_file() {
    assert_eq!(
        codes_with("hooks/.env", "TOKEN=x"),
        ["RECIPE_UNDECLARED_ROOT_ENTRY"]
    );
}

#[cfg(unix)]
#[test]
fn a_dangling_hooks_link_is_not_a_recipe_without_hooks() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&package("examples/valid/hooked-builder"), dir.path());
    fs::remove_dir_all(dir.path().join("hooks")).unwrap();
    assert!(codes(dir.path()).is_empty());
    std::os::unix::fs::symlink("nowhere", dir.path().join("hooks")).unwrap();
    assert_eq!(codes(dir.path()), ["RECIPE_MISSING_HOOKS_MANIFEST"]);
}

#[cfg(unix)]
#[test]
fn a_tool_holds_no_symlinks() {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&package("examples/valid/hooked-builder"), dir.path());
    let inside = dir.path().join("tools/command-guard/lib");
    fs::create_dir(&inside).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", inside.join("data")).unwrap();
    assert_eq!(codes(dir.path()), ["RECIPE_TOOL_SYMLINK"]);

    fs::remove_dir_all(&inside).unwrap();
    let tool = dir.path().join("tools/command-guard");
    fs::rename(&tool, dir.path().join("skills")).unwrap();
    std::os::unix::fs::symlink("../skills", &tool).unwrap();
    assert_eq!(
        codes(dir.path()),
        ["RECIPE_TOOL_SYMLINK", "RECIPE_HOOK_TOOL_UNRESOLVED"]
    );
}

#[test]
fn a_launcher_can_ask_what_its_harness_lacks() {
    let recipe = load_recipe_dir(&package("examples/valid/hooked-builder")).unwrap();
    let hooks = recipe.hooks.expect("the example has hooks");
    let all = &hooks.required_capabilities;
    assert!(hooks.missing_from(all).is_empty());
    let without_deny: Vec<Capability> = all
        .iter()
        .copied()
        .filter(|c| *c != Capability::PreToolFailClosed)
        .collect();
    assert_eq!(
        hooks.missing_from(&without_deny),
        [Capability::PreToolFailClosed]
    );
    assert_eq!(hooks.missing_from(&[]).len(), all.len());
}

#[test]
fn hooks_and_contracts_survive_a_round_trip() {
    let recipe = load_recipe_dir(&package("examples/valid/hooked-builder")).unwrap();
    let hooks = recipe.hooks.unwrap();
    let written = serde_yaml::to_string(&hooks).unwrap();
    assert_eq!(
        serde_yaml::from_str::<HookManifest>(&written).unwrap(),
        hooks
    );
    assert!(schema_accepts("recipe-hooks.schema.json", &written));

    let tool = &recipe.tools["build-service"];
    let written = serde_yaml::to_string(tool).unwrap();
    assert_eq!(
        &serde_yaml::from_str::<agent_recipe::ToolManifest>(&written).unwrap(),
        tool
    );
    assert!(schema_accepts("tool-manifest.schema.json", &written));
}

#[test]
fn contract_rules_and_schema_agree() {
    const MALFORMED: &str = "RECIPE_MALFORMED_TOOL_MANIFEST";
    const INVALID: &str = "RECIPE_INVALID_TOOL_CONTRACT";
    // `false`: a JSON Schema cannot express this rule.
    let refused = [
        ("protocol: subprocess", "protocol: mcp-stdio", INVALID, true),
        ("id: example.build-service", "id: build", INVALID, true),
        ("  version: 1.0.0", "  version: 1.0", MALFORMED, true),
        ("  version: 1.0.0", "  version: \"1.0\"", INVALID, true),
        ("https://example.com", "http://example.com", INVALID, true),
        (
            "0123456789abcdef0123456789abcdef01234567",
            "main",
            INVALID,
            true,
        ),
        ("ref: build-service", "ref: $TOKEN", INVALID, true),
        ("delivery: proxy-injected", "delivery: env", MALFORMED, true),
        ("timeout_s: 5400", "timeout_s: 0", INVALID, true),
        ("timeout_s: 5400", "timeout_s: 14401", INVALID, true),
        ("--recipe={recipe}", "--{recipe}", INVALID, false),
        ("--recipe={recipe}", "--{recipe}=x", INVALID, false),
        ("--recipe={recipe}", "-{recipe}", INVALID, false),
        ("--recipe={recipe}", "--recipe", INVALID, false),
        ("[recipe, commit]", "[recipe]", INVALID, false),
        (
            "additionalProperties: false",
            "additionalProperties: true",
            INVALID,
            true,
        ),
        ("enum: [check, test]", "enum: []", INVALID, true),
        ("enum: [check, test]", "enum: [--force]", INVALID, true),
        ("enum: [check, test]", "enum: [\"\"]", INVALID, true),
        ("enum: [check, test]", "enum: [\"a\\nb\"]", INVALID, true),
        (", enum: [check, test]", "", INVALID, true),
        (
            "enum: [check, test]",
            "enum: [a], pattern: a",
            INVALID,
            true,
        ),
        ("[0-9a-f]{40}", "[0-9", INVALID, false),
        ("[0-9a-f]{40}", "a)|(b", INVALID, false),
        ("[0-9a-f]{40}", "(?=a)a", INVALID, false),
        ("\"[0-9a-f]{40}\"", r"'\w+'", INVALID, false),
        ("[0-9a-f]{40}", "(?x)a # b", INVALID, false),
        ("[0-9a-f]{40}", "(?i)a", INVALID, false),
        ("[0-9a-f]{40}", "(?P<n>a)", INVALID, false),
        ("\"[0-9a-f]{40}\"", "'\\p{L}+'", INVALID, false),
        ("\"[0-9a-f]{40}\"", "'\\bA'", INVALID, false),
        ("\"[0-9a-f]{40}\"", "'\\<a'", INVALID, false),
        ("[0-9a-f]{40}", "[a&&b]", INVALID, false),
        ("[0-9a-f]{40}", "[[:alpha:]]", INVALID, false),
        ("[0-9a-f]{40}", "a**", INVALID, false),
        ("\"[0-9a-f]{40}\"", "'^?a'", INVALID, false),
        ("\"[0-9a-f]{40}\"", "'[^]a[b]'", INVALID, false),
        ("\"[0-9a-f]{40}\"", r"'a\-b'", INVALID, false),
        ("[0-9a-f]{40}", "a{2}{3}", INVALID, false),
        ("[0-9a-f]{40}", "a{,3}", INVALID, false),
        ("[0-9a-f]{40}", "a*+", INVALID, false),
        ("effects: remote-compute", "effects: some", MALFORMED, true),
        ("{code: 1,", "{code: 0,", INVALID, false),
        ("{code: 1,", "{code: 256,", MALFORMED, true),
        ("class: pass", "class: good", MALFORMED, true),
        ("retry: never", "retry: always", MALFORMED, true),
        (
            "timeout_s: 5400",
            "timeout_s: 1\n  timeout_s: 2",
            MALFORMED,
            true,
        ),
    ];
    let valid = example("tools/build-service/tool.yaml");
    for (from, to, code, in_schema) in refused {
        let changed = change(&valid, from, to);
        let found = codes_with("tools/build-service/tool.yaml", &changed);
        assert!(found.contains(&code.to_string()), "{to:?}: {found:?}");
        assert_eq!(
            schema_accepts("tool-manifest.schema.json", &changed),
            !in_schema,
            "{to:?}: the schema"
        );
    }
    let null = format!(
        "{}contract: null\n",
        valid.split_once("contract:").unwrap().0
    );
    assert_eq!(
        codes_with("tools/build-service/tool.yaml", &null),
        [MALFORMED]
    );
}

#[test]
fn a_command_says_which_program_it_means() {
    let valid = example("tools/command-guard/tool.yaml");
    for (command, is_clear) in [
        ("./guard.sh", true),
        ("./bin/guard.sh", true),
        ("/usr/bin/env", true),
        ("python3", true),
        ("bin/guard.sh", false),
        (r"bin\guard.exe", false),
        (r"./..\guard.exe", false),
        ("123", false),
        ("'C:guard.exe'", false),
        ("../guard.sh", false),
        ("./../guard.sh", false),
        ("./bin/../../guard.sh", false),
        (".guard", false),
        ("\" \"", false),
        ("./", false),
    ] {
        let changed = change(&valid, "./guard.sh", command);
        let found = codes_with("tools/command-guard/tool.yaml", &changed);
        assert_eq!(found.is_empty(), is_clear, "{command}: {found:?}");
        assert_eq!(
            schema_accepts("tool-manifest.schema.json", &changed),
            is_clear,
            "{command}: the schema"
        );
    }
}

#[test]
fn no_pattern_lets_a_flag_through() {
    let input = |pattern: &str| ToolInput {
        r#type: InputType::String,
        pattern: Some(pattern.to_string()),
        r#enum: None,
        description: None,
    };
    let anything = input("[^~]*");
    assert!(anything.accepts("main"));
    for value in ["", "-f", "--force", "a\nb", "a\u{7f}"] {
        assert!(!anything.accepts(value), "{value:?}");
    }
    // The pattern covers the whole value, whichever way it is written.
    assert!(!input("ab|cd").accepts("abd"));
    assert!(!input("ab").accepts("abc"));
    assert!(input("ab|cd").accepts("cd"));
}
