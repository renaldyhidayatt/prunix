use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use prunix::analyzer::Candidate;
use prunix::config::Category;
use prunix::executor::{self, DeleteOutcome};
use prunix::safety::SafetyPolicy;
use tempfile::TempDir;

fn setup() -> (TempDir, PathBuf, PathBuf) {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("root");
    let home = base.join("home");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();
    (tmp, root, home)
}

fn candidate_for(policy: &SafetyPolicy, path: &Path, category: Category) -> Candidate {
    let (canonical, identity) = policy.validate_scan_candidate(path, category).unwrap();
    Candidate {
        path: canonical,
        category,
        size_bytes: 4096,
        identity,
    }
}

#[test]
fn deletes_tree_without_following_symlinks() {
    let (_tmp, root, home) = setup();
    let policy = SafetyPolicy::new(root.clone(), home);

    let target = root.join("app/target");
    fs::create_dir_all(target.join("nested")).unwrap();
    fs::write(target.join("file.txt"), b"hello").unwrap();
    fs::write(target.join(".hidden"), b"secret").unwrap();
    fs::write(target.join("nested/file.txt"), b"nested").unwrap();

    let outside_dir = root.join("outside-dir");
    fs::create_dir_all(&outside_dir).unwrap();
    fs::write(outside_dir.join("keep.txt"), b"keep").unwrap();
    let outside_file = root.join("outside-file");
    fs::write(&outside_file, b"keep").unwrap();

    std::os::unix::fs::symlink(&outside_dir, target.join("link-dir")).unwrap();
    std::os::unix::fs::symlink(&outside_file, target.join("link-file")).unwrap();

    let candidate = candidate_for(&policy, &target, Category::Project);
    let summary = executor::execute_candidates(&[candidate], &[0], &policy);

    assert_eq!(summary.deleted, 1);
    assert_eq!(summary.failed, 0);
    assert!(matches!(summary.results[0].outcome, DeleteOutcome::Deleted));
    assert!(!target.exists());
    assert!(outside_dir.join("keep.txt").exists());
    assert!(outside_file.exists());
}

#[test]
fn refuses_to_delete_after_identity_change() {
    let (_tmp, root, home) = setup();
    let policy = SafetyPolicy::new(root.clone(), home);

    let target = root.join("app/target");
    fs::create_dir_all(&target).unwrap();
    let candidate = candidate_for(&policy, &target, Category::Project);

    let old = root.join("app/target-old");
    fs::rename(&target, &old).unwrap();
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("new.txt"), b"new").unwrap();

    let summary = executor::execute_candidates(&[candidate], &[0], &policy);
    assert_eq!(summary.deleted, 0);
    assert_eq!(summary.failed, 1);
    assert!(matches!(
        summary.results[0].outcome,
        DeleteOutcome::Skipped(_)
    ));
    assert!(target.join("new.txt").exists());
    assert!(old.exists());
}

#[test]
fn refuses_to_delete_symlink_substitution() {
    let (_tmp, root, home) = setup();
    let policy = SafetyPolicy::new(root.clone(), home);

    let target = root.join("app/target");
    fs::create_dir_all(&target).unwrap();
    let candidate = candidate_for(&policy, &target, Category::Project);

    let old = root.join("app/target-old");
    fs::rename(&target, &old).unwrap();
    std::os::unix::fs::symlink(&old, &target).unwrap();

    let summary = executor::execute_candidates(&[candidate], &[0], &policy);
    assert_eq!(summary.deleted, 0);
    assert_eq!(summary.failed, 1);
    assert!(matches!(
        summary.results[0].outcome,
        DeleteOutcome::Skipped(_)
    ));
    assert!(old.exists());
    assert!(
        fs::symlink_metadata(&target)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn cli_defaults_to_dry_run_and_json_reports_structured_data() {
    let (_tmp, root, home) = setup();
    let target = root.join("app/target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("artifact"), vec![0u8; 16 * 1024]).unwrap();

    let binary = env!("CARGO_BIN_EXE_prunix");

    let dry_run = Command::new(binary)
        .args(["--root", root.to_str().unwrap(), "--category", "project"])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(dry_run.status.success(), "{:?}", dry_run);
    let stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(stdout.contains("DRY-RUN"));
    assert!(stdout.contains(&target.display().to_string()));
    assert!(target.exists());

    let json_run = Command::new(binary)
        .args([
            "--root",
            root.to_str().unwrap(),
            "--category",
            "project",
            "--json",
        ])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(json_run.status.success(), "{:?}", json_run);
    let value: serde_json::Value = serde_json::from_slice(&json_run.stdout).unwrap();
    assert_eq!(value["mode"], "dry-run");
    assert_eq!(value["category"], "project");
    assert_eq!(value["candidates"].as_array().unwrap().len(), 1);
    assert!(target.exists());

    let execute = Command::new(binary)
        .args([
            "--root",
            root.to_str().unwrap(),
            "--category",
            "project",
            "--execute",
            "--yes",
        ])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(execute.status.success(), "{:?}", execute);
    assert!(!target.exists());

    let yes_without_execute = Command::new(binary)
        .args(["--root", root.to_str().unwrap(), "--yes"])
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(!yes_without_execute.status.success());
}
