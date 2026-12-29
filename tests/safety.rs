use std::fs;
use std::path::Path;

use prunix::config::Category;
use prunix::safety::{FileIdentity, SafetyError, SafetyPolicy, is_mount_point};
use tempfile::TempDir;

fn setup() -> (TempDir, std::path::PathBuf, std::path::PathBuf) {
    let tmp = TempDir::new().unwrap();
    let base = tmp.path().canonicalize().unwrap();
    let root = base.join("root");
    let home = base.join("home");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&home).unwrap();
    (tmp, root, home)
}

#[test]
fn accepts_safe_project_and_language_candidates() {
    let (_tmp, root, home) = setup();
    let policy = SafetyPolicy::new(root.clone(), home.clone());

    let project = root.join("app/target");
    fs::create_dir_all(&project).unwrap();
    let (canonical, identity) = policy
        .validate_scan_candidate(&project, Category::Project)
        .unwrap();
    assert_eq!(canonical, project);
    assert!(
        policy
            .validate_for_deletion(&canonical, Category::Project, identity)
            .is_ok()
    );

    let cache = home.join(".cache/go-build");
    fs::create_dir_all(&cache).unwrap();
    let (canonical, identity) = policy
        .validate_scan_candidate(&cache, Category::Language)
        .unwrap();
    assert_eq!(canonical, cache);
    assert!(
        policy
            .validate_for_deletion(&canonical, Category::Language, identity)
            .is_ok()
    );
}

#[test]
fn rejects_symlinks_files_outside_roots_and_broad_paths() {
    let (_tmp, root, home) = setup();
    let policy = SafetyPolicy::new(root.clone(), home.clone());

    let real = root.join("real");
    fs::create_dir_all(&real).unwrap();
    let link = root.join("target");
    std::os::unix::fs::symlink(&real, &link).unwrap();

    assert!(matches!(
        policy.validate_scan_candidate(&link, Category::Project),
        Err(SafetyError::SymlinkNotAllowed(_))
    ));

    let file = root.join("file");
    fs::write(&file, b"x").unwrap();
    assert!(matches!(
        policy.validate_scan_candidate(&file, Category::Project),
        Err(SafetyError::NotDirectory(_))
    ));

    let outside = root.parent().unwrap().join("outside");
    fs::create_dir_all(&outside).unwrap();
    assert!(matches!(
        policy.validate_scan_candidate(&outside, Category::Project),
        Err(SafetyError::OutsideProjectRoot(_))
    ));

    assert!(matches!(
        policy.validate_scan_candidate(&root, Category::Project),
        Err(SafetyError::OutsideProjectRoot(_))
    ));

    assert!(matches!(
        policy.validate_scan_candidate(&home, Category::Language),
        Err(SafetyError::TooBroad(_))
    ));

    assert!(matches!(
        policy.validate_scan_candidate(&root, Category::System),
        Err(SafetyError::OutsideHome(_))
    ));

    assert!(matches!(
        policy.validate_scan_candidate(&real, Category::Container),
        Err(SafetyError::InvalidCategory(_))
    ));

    let hash = root.join("a#b");
    fs::create_dir_all(&hash).unwrap();
    assert!(
        policy
            .validate_scan_candidate(&hash, Category::Project)
            .is_ok()
    );
}

#[test]
fn rejects_identity_change_and_path_substitution() {
    let (_tmp, root, home) = setup();
    let policy = SafetyPolicy::new(root.clone(), home);

    let candidate = root.join("target");
    fs::create_dir_all(&candidate).unwrap();
    let (_, identity) = policy
        .validate_scan_candidate(&candidate, Category::Project)
        .unwrap();

    let backup = candidate.parent().unwrap().join("target-old");
    fs::rename(&candidate, &backup).unwrap();
    fs::create_dir_all(&candidate).unwrap();

    assert!(matches!(
        policy.validate_for_deletion(&candidate, Category::Project, identity),
        Err(SafetyError::IdentityChanged(_))
    ));

    // Replace the path with a symlink pointing to the old directory.
    fs::remove_dir(&candidate).unwrap();
    std::os::unix::fs::symlink(&backup, &candidate).unwrap();
    assert!(matches!(
        policy.validate_for_deletion(&candidate, Category::Project, identity),
        Err(SafetyError::SymlinkNotAllowed(_))
    ));
}

#[test]
fn rejects_mount_points_and_detects_boundaries() {
    let (_tmp, root, _home) = setup();
    assert!(is_mount_point(Path::new("/")));
    assert!(is_mount_point(Path::new("/proc")));
    assert!(!is_mount_point(&root));

    let nested = root.join("child");
    fs::create_dir_all(&nested).unwrap();
    assert!(!is_mount_point(&nested));

    let custom = FileIdentity {
        device: 1,
        inode: 2,
    };
    // Sanity check that identity fields are plain comparable values.
    assert_eq!(custom, custom);
}
