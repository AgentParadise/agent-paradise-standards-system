//! `apss init` command implementation.

use apss_core::config::{CONFIG_FILENAME, PROJECT_SCHEMA};
use clap::Args;
use std::path::Path;

#[derive(Args)]
pub struct InitArgs {
    /// Add a standard (format: slug@version or slug).
    /// Can be specified multiple times.
    #[arg(long = "standard", short = 's')]
    standards: Vec<String>,
}

pub fn run(args: InitArgs) -> i32 {
    let config_path = Path::new(CONFIG_FILENAME);

    if config_path.exists() {
        eprintln!("{CONFIG_FILENAME} already exists. Use 'apss install' to update.");
        return 1;
    }

    // Build config content
    let mut content = String::new();
    // Try to derive project name from directory
    let project_name = std::env::current_dir()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
        .unwrap_or_else(|| "my-project".to_string());

    content.push_str(&format!("schema: {PROJECT_SCHEMA}\n\n"));
    content.push_str("project:\n");
    content.push_str(&format!("  name: {project_name}\n"));
    content.push_str("  apss_version: v1\n\n");
    content.push_str("tool:\n");
    content.push_str("  hooks:\n");
    content.push_str("    # Keep pre-commit validation enabled unless it is temporarily blocking critical refactoring.\n");
    content.push_str("    pre_commit: true\n");

    // Add declared standards
    if !args.standards.is_empty() {
        content.push_str("\nstandards:\n");
        for spec in &args.standards {
            let (slug, version) = parse_standard_spec(spec);
            content.push_str(&format!("  {slug}:\n"));
            match resolve_standard_id(&slug) {
                Some(id) => content.push_str(&format!("    id: {id}\n")),
                None => content.push_str(
                    "    id: APS-V1-XXXX  # FIXME: Replace with correct standard ID (e.g. APS-V1-0001)\n",
                ),
            }
            content.push_str(&format!("    version: \"{version}\"\n"));
        }
    }

    // Write config
    if let Err(e) = std::fs::write(config_path, &content) {
        eprintln!("Failed to write {CONFIG_FILENAME}: {e}");
        return 1;
    }

    println!("Created {CONFIG_FILENAME}");

    // Create .apss directory structure
    if let Err(e) = std::fs::create_dir_all(".apss/bin") {
        eprintln!("Failed to create .apss/bin directory: {e}");
        return 1;
    }

    // Self-contained gitignore: only build artifacts, not config
    let apss_gitignore = Path::new(".apss/.gitignore");
    if !apss_gitignore.exists() {
        if let Err(e) = std::fs::write(apss_gitignore, "build/\nbin/\n") {
            eprintln!("Warning: failed to create .apss/.gitignore: {e}");
        }
    }

    println!();
    println!("Next steps:");
    println!("  1. Edit {CONFIG_FILENAME} to configure your standards");
    println!("  2. Run 'apss install' to build the project CLI");
    println!("  3. Run 'apss run <standard> <command>' to use it");

    0
}

/// Slug -> standard ID for officially published standards, so `apss init
/// --standard <slug>` can write a real `id:` instead of a FIXME placeholder
/// for standards it can actually resolve without a network call. Kept in
/// sync manually as standards are promoted; experimental standards are
/// deliberately excluded since their IDs are unstable pre-promotion and they
/// are not installable via crates.io.
const KNOWN_STANDARD_IDS: &[(&str, &str)] = &[
    ("code-topology", "APS-V1-0001"),
    ("architecture-fitness", "APS-V1-0002"),
    ("documentation", "APS-V1-0003"),
    ("agent-recipe", "APS-V1-0005"),
];

fn resolve_standard_id(slug: &str) -> Option<&'static str> {
    KNOWN_STANDARD_IDS
        .iter()
        .find(|(known_slug, _)| *known_slug == slug)
        .map(|(_, id)| *id)
}

fn parse_standard_spec(spec: &str) -> (String, String) {
    if let Some((slug, version)) = spec.split_once('@') {
        (slug.to_string(), version.to_string())
    } else {
        (spec.to_string(), ">=0.1.0".to_string())
    }
}
