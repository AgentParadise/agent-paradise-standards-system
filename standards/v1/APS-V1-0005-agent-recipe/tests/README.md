# Agent Recipe Standard Tests

Tests for the Agent Recipe Standard.

- Unit tests for the directory-shape schema types and the `load_recipe_dir`
  loader live alongside the implementation in `src/schema.rs`; unit tests for
  the directory validator live in `src/validate.rs`.
- `tests/fixtures/` contains real recipe directories used by those unit tests
  (a valid recipe, a recipe missing `recipe.yaml`, one with a dangling
  `default_agent`, one with a dangling `subagents` entry, one with a malformed
  `agents/*.yaml`, and a minimal recipe with no optional `skills/`/`SYSTEM.md`).
- `tests/conformance_test.rs` walks the canonical example directories under
  `examples/valid/` (asserting zero errors) and `examples/invalid/` (asserting
  each case emits the error code declared in its `README.md` `# Expect:`
  header), so the shipped examples never drift from the validator's behavior.
- `tests/hooks_test.rs` and `tests/http_tools_test.rs` change one thing at a
  time in a valid file, and let both the validator and the shipped JSON Schema
  judge it. The schema gets the values that this crate's YAML reader found, so
  this shows that the two sets of rules agree. It does not show how another
  YAML reader sees the file. A case says so when the schema cannot express a
  rule: the validator is authoritative.
- `tests/vectors_test.rs` lets the crate accept or refuse the inputs in
  `fixtures/http-requests.json`, and checks the vectors for slips.
- `tests/round_trip_test.rs` is the generate-leg guarantee: it scaffolds a
  recipe with `scaffold_recipe` into a temp directory and asserts
  `validate_recipe_dir` reports zero errors, so the template can never emit a
  non-conformant recipe.

These tests cover declarations and input values. The crate makes no request,
classifies no answer and collects no files. Those are obligations of a consumer,
which can test itself with the vectors in [`fixtures/`](../fixtures/README.md).

## Running Tests

```bash
cargo test -p apss-v1-0005-agent-recipe
```
