use std::fs;
use std::path::PathBuf;

use prunix::analyzer;
use prunix::config::{Category, Config};
use prunix::scanner;
use tempfile::TempDir;

fn config(root: PathBuf, home: PathBuf, category: Category) -> Config {
    Config {
        root,
        home,
        category,
        min_size_mb: 0,
        limit: 0,
        execute: false,
        assume_yes: false,
        json: false,
    }
}

fn make_dir(path: &PathBuf) {
    fs::create_dir_all(path).unwrap();
}

#[test]
fn project_scanner_finds_artifacts_and_prunes_symlinks() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("root");
    let home = base.join("home");
    let outside = base.join("outside");

    make_dir(&root.join("app/target/nested/out"));
    make_dir(&root.join("app/src"));
    make_dir(&root.join("app/node_modules/pkg"));
    make_dir(&root.join("app/cmake-build-debug"));
    make_dir(&root.join("other/dist"));
    make_dir(&outside.join("target"));
    std::os::unix::fs::symlink(outside.join("target"), root.join("app/linked_target")).unwrap();

    fs::write(root.join("app/src/main.rs"), b"fn main() {}").unwrap();
    fs::write(root.join("app/target/artifact.bin"), vec![0u8; 32 * 1024]).unwrap();
    fs::write(
        root.join("app/node_modules/pkg/index.js"),
        b"module.exports = 1;",
    )
    .unwrap();

    let cfg = config(root.clone(), home, Category::Project);
    let result = scanner::scan(&cfg);
    let mut paths: Vec<_> = result
        .discovered
        .iter()
        .map(|item| item.path.clone())
        .collect();
    paths.sort();

    assert!(paths.contains(&root.join("app/target")));
    assert!(paths.contains(&root.join("app/node_modules")));
    assert!(paths.contains(&root.join("app/cmake-build-debug")));
    assert!(paths.contains(&root.join("other/dist")));

    // Source dirs and symlinked targets are not candidates.
    assert!(!paths.iter().any(|path| path.ends_with("app/src")));
    assert!(!paths.iter().any(|path| path.ends_with("linked_target")));
    // Nested artifacts inside a matched artifact are pruned.
    assert!(!paths.iter().any(|path| path.ends_with("nested/out")));
    assert!(!paths.iter().any(|path| path.starts_with(&outside)));

    for item in &result.discovered {
        assert_eq!(item.category, Category::Project);
    }
}

#[test]
fn project_scanner_does_not_select_root_itself() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("target");
    let home = base.join("home");
    make_dir(&root);
    make_dir(&home);

    let cfg = config(root.clone(), home, Category::Project);
    let result = scanner::scan(&cfg);
    assert!(result.discovered.is_empty());
}

#[test]
fn language_scanner_uses_custom_home_and_rejects_symlinks() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("root");
    let home = base.join("home");
    let outside = base.join("outside");

    make_dir(&root);
    make_dir(&home.join(".cache/go-build"));
    make_dir(&home.join(".cargo/registry/cache"));
    make_dir(&outside.join("pip"));
    make_dir(&home.join(".cache"));
    std::os::unix::fs::symlink(outside.join("pip"), home.join(".cache/pip")).unwrap();

    let cfg = config(root, home.clone(), Category::Language);
    let result = scanner::scan(&cfg);
    let paths: Vec<_> = result
        .discovered
        .iter()
        .map(|item| item.path.clone())
        .collect();

    assert!(paths.contains(&home.join(".cache/go-build")));
    assert!(paths.contains(&home.join(".cargo/registry/cache")));
    assert!(!paths.iter().any(|path| path.ends_with(".cache/pip")));
}

#[test]
fn analyzer_filters_by_min_size_and_sorts_largest_first() {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("root");
    let home = base.join("home");

    make_dir(&root.join("big/target"));
    make_dir(&root.join("small/node_modules"));
    make_dir(&home);
    fs::write(root.join("big/target/blob"), vec![0u8; 2 * 1024 * 1024]).unwrap();
    fs::write(root.join("small/node_modules/index.js"), b"x").unwrap();

    let cfg = config(root.clone(), home, Category::Project);
    let result = scanner::scan(&cfg);
    let candidates = analyzer::analyze(result.discovered, 0);
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].path, root.join("big/target"));
    assert!(candidates[0].size_bytes >= candidates[1].size_bytes);
    assert!(candidates[0].size_bytes >= 2 * 1024 * 1024);

    // A 1 MB threshold excludes the tiny node_modules tree.
    let result = scanner::scan(&cfg);
    let filtered = analyzer::analyze(result.discovered, 1);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].path, root.join("big/target"));
}
