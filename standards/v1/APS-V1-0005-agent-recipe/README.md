# Agent Recipe Standard

**ID:** `APS-V1-0005` (until 0.3.0: `EXP-V1-0005`)
**Type:** Standard
**Slug:** `agent-recipe`
**Version:** `1.1.0`

A declarative, harness-neutral **directory shape** for an agent recipe: what agent(s) to run
(harness, model, reasoning effort, skills, system instructions), independent of where or how it
executes. Adopted from the `pi.recipes` shape. See [docs/00_overview.md](docs/00_overview.md)
for a quick tour and [docs/01_spec.md](docs/01_spec.md) for the normative specification.

## Credits / Prior Art

The recipe-directory concept is **derived from [pi.recipes](https://introspection.dev)**, the
recipe format from the **introspection.dev** project (reference implementation:
[introspection-recipes/pi-codex](https://github.com/introspection-recipes/pi-codex)). pi.recipes
established the core idea this standard builds on - an agent run captured as a reusable, declarative
artifact (agent, model, skills, instructions) rather than reconstructed from CLI flags each time.
APS-V1-0005 generalizes that idea into a harness-neutral, language-neutral directory standard, and
is **inspired by pi.recipes, not compatible with it** - semantics changed (enforced `tools`, the
`harness` field) that make a pi recipe fail to load here. See
[docs/04-rationale-and-prior-art.md](docs/04-rationale-and-prior-art.md) for the full derivation
story and the deliberate deltas.

A recipe is a directory (the presence of `recipe.yaml` is the marker):

```text
pr-reviewer/
  recipe.yaml            # name, version, default_agent
  agents/
    main.yaml             # harness, model, skills, system_instructions, tools, subagents
    reviewer.yaml
  skills/
    code-review/
  tools/                  # programs or HTTP requests the recipe brings
  hooks/hooks.yaml        # rules the harness enforces
  SYSTEM.md
```

See [examples/valid/pr-reviewer/](examples/valid/pr-reviewer/) for this recipe as a real directory,
and `agent_recipe::load_recipe_dir` (in `src/schema.rs`) for the canonical loader.

## The Triad

- **Shape** - `src/schema.rs`: typed structs + `load_recipe_dir(path)`.
- **Validate** - `src/validate.rs`: `validate_recipe_dir(path) -> Diagnostics`, built on the loader.
- **Generate** - `src/generate.rs` + `templates/recipe/`: `scaffold_recipe(name, dest)`; output always validates.

## CLI

```bash
# Scaffold a new conformant recipe directory
cargo run -p aps-cli --bin apss-dev -- run agent-recipe create my-recipe [--dir <parent>]

# Validate a recipe directory (exit 0 = clean, 1 = errors)
cargo run -p aps-cli --bin apss-dev -- run agent-recipe validate ./my-recipe
```

(slug aliases: `recipe`, `aps-v1-0005`, `exp-v1-0005`)

## Index

- [standard.toml](standard.toml)
- [Overview](docs/00_overview.md)
- [Specification](docs/01_spec.md)
- [Syntropic137 Mapping](docs/03-syntropic137-mapping.md)
- [Rationale and Prior Art](docs/04-rationale-and-prior-art.md)
- [JSON Schemas](schemas/) for `hooks.yaml` and `tool.yaml`
- [Examples](examples/)
- [Conformance vectors](fixtures/) for consumers
- [Tests](tests/)
- [Agent Skills](agents/skills/)

## From 1.0.0 to 1.1.0

Every valid 1.0.0 recipe stays valid and means the same. The rules for YAML scalars in
section 5.4 bind `http` tools only, and are advice for all others. Two things changed for those who
depend on this crate from the git repository (1.0.0 was never published as a crate):

- **Rust types changed at source level.** In `ToolManifest`, `command` and `args` are now
  `Option`. So are `argv` in `Operation` and `exit_codes` in `ToolContract`. `ToolProtocol`,
  `ToolManifest`, `ToolContract`, `Operation`, `InputType` and `ToolInput` got new variants or
  fields and are `#[non_exhaustive]`: read them with serde instead of building them field by
  field, and give a `match` a last arm that refuses what it does not know.
- **Two diagnostics changed their code** for a `subprocess` tool that was refused before and still
  is. An input of type `integer` or `boolean`, and a field that is only known since 1.1.0
  (`http`, `statuses`, `max_length`, `minimum`, `maximum`), were
  `RECIPE_MALFORMED_TOOL_MANIFEST`, which stops the loader. Now the recipe loads, and the
  validator reports `RECIPE_INVALID_TOOL_CONTRACT`. So a consumer MUST validate a recipe, and not
  only load it.

## Validation

```bash
# Structural (meta-standard) check of this crate's package layout:
cargo run -p aps-cli --bin apss-dev -- v1 validate standard APS-V1-0005
cargo test -p apss-v1-0005-agent-recipe
```
