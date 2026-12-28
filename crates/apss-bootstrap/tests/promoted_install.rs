//! `apss install` in a project that still names a promoted experiment.
//!
//! Every run has an empty `PATH`, so it stops at the cargo build, after the lockfile.

use std::path::Path;
use std::process::Command;

const CONFIG: &str = "schema: apss.project/v1
project:
  name: t
  apss_version: v1
standards:
  agent-recipe:
    id: EXP-V1-0005
    version: \">=0.3.0\"
";

fn install(project: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_apss"))
        .arg("install")
        .args(args)
        .current_dir(project)
        .env("PATH", "")
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("apss.yaml"), CONFIG).unwrap();
    dir
}

#[test]
fn locked_leaves_an_old_lockfile_alone() {
    let dir = project();
    let lockfile = dir.path().join("apss.lock");
    install(dir.path(), &[]);
    let old = std::fs::read_to_string(&lockfile)
        .unwrap()
        .replace("APS-V1-0005", "EXP-V1-0005");
    assert!(old.contains("EXP-V1-0005"));
    std::fs::write(&lockfile, &old).unwrap();

    let stderr = install(dir.path(), &["--locked"]);
    assert!(!stderr.contains("Lockfile would change"), "{stderr}");
    assert_eq!(std::fs::read_to_string(&lockfile).unwrap(), old);
}

#[test]
fn a_bundle_from_before_the_promotion_is_used() {
    let dir = project();
    let bundle = dir.path().join("bundle");
    std::fs::create_dir(&bundle).unwrap();
    std::fs::write(
        bundle.join("bundle.toml"),
        "schema = \"apss.bundle/v1\"\nid = \"EXP-V1-0005\"\nversion = \"0.3.0\"\n",
    )
    .unwrap();

    install(dir.path(), &["--bundle-dir", "bundle"]);
    let lockfile = std::fs::read_to_string(dir.path().join("apss.lock")).unwrap();
    assert!(lockfile.contains("bundle+file://"), "{lockfile}");

    // Somebody who asks for the official release must not get the experiment.
    let official = CONFIG
        .replace("EXP-V1-0005", "APS-V1-0005")
        .replace(">=0.3.0", ">=1.0.0");
    std::fs::write(dir.path().join("apss.yaml"), official).unwrap();
    let stderr = install(dir.path(), &["--bundle-dir", "bundle"]);
    assert!(stderr.contains("asks for >=1.0.0"), "{stderr}");
}
