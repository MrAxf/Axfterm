use super::*;

/// Salida real de `git status --porcelain=v2 -z --branch` (NUL como `\0`).
const MIXED: &str = concat!(
    "# branch.oid 2b4193b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6\0",
    "# branch.head main\0",
    "# branch.upstream origin/main\0",
    "# branch.ab +2 -1\0",
    "1 .M N... 100644 100644 100644 aaaaaaa aaaaaaa crates/app/src/main.rs\0",
    "1 M. N... 100644 100644 100644 bbbbbbb ccccccc docs/plan.md\0",
    "1 MM N... 100644 100644 100644 bbbbbbb ccccccc docs/progress.md\0",
    "1 A. N... 000000 100644 100644 0000000 ddddddd nuevo con espacios.txt\0",
    "1 .D N... 100644 100644 000000 eeeeeee eeeeeee borrado.rs\0",
    "2 R. N... 100644 100644 100644 fffffff fffffff R100 crates/term_view/src/links/url.rs\0crates/term_view/src/url.rs\0",
    "u UU N... 100644 100644 100644 100644 1111111 2222222 3333333 Cargo.lock\0",
    "? ñandú.md\0",
    "? target-extra/\0",
);

#[test]
fn parses_branch_headers() {
    let status = parse(MIXED);
    assert_eq!(
        status.branch,
        Branch {
            head: Some("main".into()),
            oid: Some("2b4193b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6".into()),
            upstream: Some("origin/main".into()),
            ahead: 2,
            behind: 1,
        }
    );
    assert_eq!(status.branch.display(), "main");
}

#[test]
fn parses_every_record_kind() {
    let status = parse(MIXED);
    let paths: Vec<&str> = status.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "crates/app/src/main.rs",
            "docs/plan.md",
            "docs/progress.md",
            "nuevo con espacios.txt",
            "borrado.rs",
            "crates/term_view/src/links/url.rs",
            "Cargo.lock",
            "ñandú.md",
            "target-extra/",
        ]
    );
    let renamed = &status.files[5];
    assert_eq!(renamed.kind, StatusKind::Renamed);
    assert_eq!(
        renamed.orig_path.as_deref(),
        Some("crates/term_view/src/url.rs")
    );
    assert_eq!(renamed.index, Change::Renamed);
    assert_eq!(status.files[6].kind, StatusKind::Unmerged);
}

#[test]
fn files_fall_into_groups() {
    let status = parse(MIXED);
    let groups: Vec<Vec<Group>> = status.files.iter().map(FileStatus::groups).collect();
    assert_eq!(groups[0], [Group::Changes]);
    assert_eq!(groups[1], [Group::Staged]);
    assert_eq!(groups[2], [Group::Staged, Group::Changes]);
    assert_eq!(groups[3], [Group::Staged]);
    assert_eq!(groups[6], [Group::Conflicts]);
    assert_eq!(groups[7], [Group::Changes]);
}

#[test]
fn badges_follow_the_worktree_first() {
    let status = parse(MIXED);
    let badges: Vec<Badge> = status.files.iter().map(FileStatus::badge).collect();
    assert_eq!(
        badges,
        [
            Badge::Modified,
            Badge::Modified,
            Badge::Modified,
            Badge::Added,
            Badge::Deleted,
            Badge::Renamed,
            Badge::Conflict,
            Badge::Untracked,
            Badge::Untracked,
        ]
    );
}

#[test]
fn decorations_bubble_up_the_worst_badge() {
    let decorations = parse(MIXED).decorations();
    assert_eq!(decorations.get("docs/plan.md"), Some(Badge::Modified));
    assert_eq!(decorations.get("docs"), Some(Badge::Modified));
    assert_eq!(
        decorations.get("crates"),
        Some(Badge::Renamed.max(Badge::Modified))
    );
    assert_eq!(decorations.get(""), Some(Badge::Conflict));
    assert_eq!(decorations.get("README.md"), None);
    // Dentro de una carpeta sin seguimiento, todo lo está.
    assert_eq!(decorations.get("target-extra"), Some(Badge::Untracked));
    assert_eq!(
        decorations.get("target-extra/a/b.txt"),
        Some(Badge::Untracked)
    );
}

#[test]
fn decorations_rebase_to_a_subfolder_project() {
    let decorations = parse(MIXED).decorations().rebase("crates/app");
    assert_eq!(decorations.get("src/main.rs"), Some(Badge::Modified));
    assert_eq!(decorations.get("src"), Some(Badge::Modified));
    assert_eq!(decorations.get("docs/plan.md"), None);
}

#[test]
fn decorations_count_changes_under_a_folder() {
    let decorations = parse(MIXED).decorations();
    assert_eq!(decorations.changed_count(), 9);
    let docs = decorations.summary("docs");
    assert_eq!(docs.total(), 2);
    assert_eq!(docs.by_badge, vec![(Badge::Modified, 2)]);
    let root = decorations.summary("");
    assert_eq!(root.total(), 9);
    assert_eq!(root.worst(), Some(Badge::Conflict));
    // «docs» no cuenta lo de «docs-extra» ni el propio prefijo suelto.
    assert_eq!(decorations.summary("doc").total(), 0);
    let untracked: Vec<_> = decorations
        .changed()
        .filter(|(_, _, dir)| *dir)
        .map(|(path, ..)| path)
        .collect();
    assert_eq!(untracked, ["target-extra"]);
    let app = decorations.rebase("crates/app");
    assert_eq!(
        app.changed().map(|(path, ..)| path).collect::<Vec<_>>(),
        ["src/main.rs"]
    );
}

#[test]
fn detached_and_initial_heads() {
    let detached = parse("# branch.oid 0123456789abcdef\0# branch.head (detached)\0");
    assert_eq!(detached.branch.head, None);
    assert_eq!(detached.branch.display(), "(0123456)");
    let initial = parse("# branch.oid (initial)\0# branch.head main\0? a.txt\0");
    assert_eq!(initial.branch.oid, None);
    assert_eq!(initial.branch.display(), "main");
    assert_eq!(initial.files.len(), 1);
    let empty = parse("# branch.oid (initial)\0# branch.head (detached)\0");
    assert_eq!(empty.branch.display(), "(sin commits)");
}

#[test]
fn malformed_records_are_skipped() {
    let status = parse("1 .M short\0x what\0? ok.txt\0");
    assert_eq!(status.files.len(), 1);
    assert_eq!(status.files[0].path, "ok.txt");
}

#[test]
fn names_and_dirs() {
    let status = parse(MIXED);
    assert_eq!(status.files[0].name(), "main.rs");
    assert_eq!(status.files[0].dir(), "crates/app/src");
    assert_eq!(status.files[3].dir(), "");
    assert_eq!(status.files[8].name(), "target-extra");
}

#[test]
fn submodules_and_nested_repos_cannot_be_discarded() {
    let status = parse(concat!(
        "1 .M S.M. 160000 160000 160000 a b vendor/lib\0",
        "1 .M N... 100644 100644 100644 a b src/a.rs\0",
        "? otro-repo/\0",
        "? gen/out.rs\0",
    ));
    let flags: Vec<(bool, bool, bool)> = status
        .files
        .iter()
        .map(|file| (file.submodule, file.is_nested_repo(), file.can_discard()))
        .collect();
    assert_eq!(
        flags,
        [
            (true, false, false),
            (false, false, true),
            (false, true, false),
            (false, false, true)
        ]
    );
}

#[test]
fn new_folders_are_listed_file_by_file() {
    assert!(ARGS.contains(&"--untracked-files=all"));
}
