# Agent Recipe Standard Examples

As of the directory-shape rework (see `docs/01_spec.md`), a recipe is a
**directory**, not a single YAML file.

These directories are the **canonical fixtures** the directory validator
(`validate::validate_recipe_dir`) is tested against, and which downstream
consumers (Plan B / `itmux`) vendor (plan revision R9). Each `invalid/<case>/`
directory declares the error code it must trigger in its `README.md`
(`# Expect: <CODE>`); `tests/conformance_test.rs` walks both trees and asserts
`valid/` produces zero errors and each `invalid/` case emits its declared code.

## Valid Examples

| Example | Description |
|---------|--------------|
| `valid/pr-reviewer/` | A complete, conformant recipe directory: `recipe.yaml`, two agents (`main` with a `claude` harness, a subagent, skills, tools, and an append `system_instructions`; `reviewer` with a `codex` harness), a `SYSTEM.md`, and a bundled `skills/code-review/` package. |
| `valid/hooked-builder/` | A hook for every event, and a build tool with a contract. |
| `valid/issue-triager/` | A REST API as a tool, with `protocol: http` and no program. |
| `valid/ticket-desk/` | An HTTP tool with typed inputs, a nested JSON body, free text and an operation without inputs. |
| `valid/page-reviewer/` | A tool that returns pictures, with `returns_files: true`. |
| `valid/agnostic-agent-recipe-provided-tool/` | An agent for any harness that brings its own tool. |
| `valid/dual-axis-prompt/` | `SYSTEM.md` and `harness_prompt` combined. |

## Invalid Examples

| Example | Expected code |
|---------|---------------|
| `invalid/agnostic-agent-uses-builtin/` | `RECIPE_AGNOSTIC_AGENT_USES_BUILTIN_TOOL` |
| `invalid/ambiguous-tool-command/` | `RECIPE_INVALID_TOOL_MANIFEST` |
| `invalid/empty-agent-name/` | `RECIPE_EMPTY_AGENT_NAME` |
| `invalid/empty-instructions-content/` | `RECIPE_EMPTY_INSTRUCTIONS_CONTENT` |
| `invalid/empty-model-name/` | `RECIPE_EMPTY_MODEL_NAME` |
| `invalid/empty-recipe-name/` | `RECIPE_EMPTY_RECIPE_NAME` |
| `invalid/from-cycle/` | `RECIPE_FROM_CYCLE` |
| `invalid/from-unresolved/` | `RECIPE_FROM_UNRESOLVED` |
| `invalid/from-widens-delegation/` | `RECIPE_FROM_WIDENS_DELEGATION` |
| `invalid/from-widens-tools/` | `RECIPE_FROM_WIDENS_TOOLS` |
| `invalid/hook-capability-undeclared/` | `RECIPE_HOOK_CAPABILITY_UNDECLARED` |
| `invalid/hook-tool-unresolved/` | `RECIPE_HOOK_TOOL_UNRESOLVED` |
| `invalid/hooks-in-extra-paths/` | `RECIPE_HOOKS_IN_EXTRA_PATHS` |
| `invalid/http-boolean-in-path/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-free-text-in-query/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-get-with-json/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-input-with-two-rules/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-integer-with-pattern/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-integer-without-maximum/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-json-integer-too-large/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-json-nested-partial-value/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-json-partial-value/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-json-too-deep/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-max-length-too-large/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-path-leaves-prefix/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-path-names-host/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-path-partial-segment/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-path-value-with-slash/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-query-partial-value/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-status-not-an-integer/` | `RECIPE_MALFORMED_TOOL_MANIFEST` |
| `invalid/http-status-out-of-range/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-status-twice/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-tool-returns-files/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-tool-with-argv/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-tool-with-command/` | `RECIPE_INVALID_TOOL_MANIFEST` |
| `invalid/http-tool-with-empty-args/` | `RECIPE_INVALID_TOOL_MANIFEST` |
| `invalid/http-tool-with-exit-codes/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/http-tool-with-headers/` | `RECIPE_MALFORMED_TOOL_MANIFEST` |
| `invalid/http-tool-with-url/` | `RECIPE_MALFORMED_TOOL_MANIFEST` |
| `invalid/http-tool-without-credential/` | `RECIPE_MALFORMED_TOOL_MANIFEST` |
| `invalid/http-tool-without-statuses/` | `RECIPE_MALFORMED_TOOL_MANIFEST` |
| `invalid/invalid-hook/` | `RECIPE_INVALID_HOOK` |
| `invalid/invalid-judge-manifest/` | `RECIPE_INVALID_JUDGE_MANIFEST` |
| `invalid/invalid-skill-ref/` | `RECIPE_INVALID_SKILL_REF` |
| `invalid/invalid-tool-contract/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/invalid-tool-manifest/` | `RECIPE_INVALID_TOOL_MANIFEST` |
| `invalid/invalid-tool-ref/` | `RECIPE_INVALID_TOOL_REF` |
| `invalid/malformed-agent/` | `RECIPE_MALFORMED_HARNESS_YAML` |
| `invalid/malformed-eval-case/` | `RECIPE_MALFORMED_EVAL_CASE` |
| `invalid/malformed-hooks/` | `RECIPE_MALFORMED_HOOKS` |
| `invalid/malformed-manifest/` | `RECIPE_MALFORMED_MANIFEST` |
| `invalid/mcp-agent-unmentioned-server/` | `RECIPE_MCP_AGENT_WIDENS_POLICY` |
| `invalid/mcp-agent-widens-policy/` | `RECIPE_MCP_AGENT_WIDENS_POLICY` |
| `invalid/mcp-from-widens-policy/` | `RECIPE_MCP_FROM_WIDENS_POLICY` |
| `invalid/missing-hooks-manifest/` | `RECIPE_MISSING_HOOKS_MANIFEST` |
| `invalid/missing-marker/` | `RECIPE_MISSING_MARKER` |
| `invalid/missing-tool-manifest/` | `RECIPE_MISSING_TOOL_MANIFEST` |
| `invalid/skill-pinned-latest/` | `RECIPE_SKILL_UNPINNED` |
| `invalid/subagent-widens-mcp/` | `RECIPE_SUBAGENT_WIDENS_MCP` |
| `invalid/subagent-widens-tools/` | `RECIPE_SUBAGENT_WIDENS_TOOLS` |
| `invalid/subprocess-tool-with-http/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/subprocess-tool-with-integer/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/subprocess-tool-with-max-length/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/subprocess-tool-with-statuses/` | `RECIPE_INVALID_TOOL_CONTRACT` |
| `invalid/undeclared-root-entry/` | `RECIPE_UNDECLARED_ROOT_ENTRY` |
| `invalid/unresolved-default-agent/` | `RECIPE_DEFAULT_AGENT_UNRESOLVED` |
| `invalid/unresolved-subagent/` | `RECIPE_SUBAGENT_UNRESOLVED` |

`RECIPE_DUPLICATE_AGENT` (two agent files sharing a stem, e.g. `main.yaml` and
`main.yml`) is exercised by the `tests/fixtures/duplicate-agent/` loader
fixture rather than an example directory, since a `.yaml`/`.yml` collision is
awkward to ship as a reviewable example. `RECIPE_IO_ERROR` is not
example-backed (it requires an induced filesystem failure).

Additional schema-level fixtures exercising the loader (`load_recipe_dir`)
directly - including a minimal recipe with no optional `skills/`/`SYSTEM.md` -
live under `tests/fixtures/`; see `tests/README.md`.

## Purpose

Examples serve to:
1. Demonstrate proposed patterns
2. Exercise the validator's error-code coverage in automated tests
