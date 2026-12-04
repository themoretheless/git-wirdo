mod support;
use git_wirdo::{
    app::{Action, App},
    git::ConflictPreview,
    model::ViewMode,
};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
use support::TestRepo;

fn set_stages(repo: &TestRepo, path: &str, stages: &[(u8, &str, &[u8])]) {
    let mut entries = format!("0 {}\t{path}\n", "0".repeat(40));
    for (stage, mode, bytes) in stages {
        fs::write(repo.path.join("payload"), bytes).unwrap();
        let oid = repo.git(&["hash-object", "-w", "--no-filters", "payload"]);
        entries.push_str(&format!("{mode} {} {stage}\t{path}\n", oid.trim()));
    }
    let mut child = Command::new("git")
        .arg("-C")
        .arg(&repo.path)
        .args(["update-index", "--index-info"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(entries.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
}

#[test]
fn previews_show_exact_stages_and_never_change_index_files_or_refs() {
    let repo = support::merge_conflict();
    let before_index = repo.git(&["ls-files", "--stage"]);
    let before_refs = repo.git(&["show-ref"]);
    let before_file = fs::read(repo.path.join("conflict.txt")).unwrap();
    let git = repo.open();
    for (side, expected) in [
        (ConflictPreview::Base, "base\n"),
        (ConflictPreview::Ours, "ours\n"),
        (ConflictPreview::Theirs, "theirs\n"),
    ] {
        assert!(
            git.conflict_preview(Path::new("conflict.txt"), side)
                .unwrap()
                .ends_with(expected)
        );
    }
    let mut app = App::new(git).unwrap();
    app.set_view(ViewMode::Conflicts);
    for label in ["Base (stage 1)", "Ours (stage 2)", "Theirs (stage 3)"] {
        app.handle(Action::ToggleComparison);
        assert!(!app.message_is_error(), "{}", app.message());
        assert!(app.detail_text().contains(label));
    }
    assert_eq!(repo.git(&["ls-files", "--stage"]), before_index);
    assert_eq!(repo.git(&["show-ref"]), before_refs);
    assert_eq!(
        fs::read(repo.path.join("conflict.txt")).unwrap(),
        before_file
    );
    repo.git(&["merge", "--abort"]);
    assert!(
        app.repository()
            .conflict_preview(Path::new("conflict.txt"), ConflictPreview::Base)
            .is_err()
    );
}

#[test]
fn absent_binary_symlink_and_large_stages_have_safe_previews_with_literal_paths() {
    let repo = TestRepo::new();
    repo.write("base", "base");
    repo.commit_all("base");
    let name = "literal [a] ü";
    let binary = b"binary\0payload";
    let huge = vec![b'a'; 256 * 1024 + 1];
    set_stages(
        &repo,
        name,
        &[(2, "120000", b"../outside"), (3, "100644", binary)],
    );
    let git = repo.open();
    let path = Path::new(name);
    assert!(
        git.conflict_preview(path, ConflictPreview::Base)
            .unwrap()
            .contains("Absent on this side")
    );
    let link = git.conflict_preview(path, ConflictPreview::Ours).unwrap();
    assert!(link.contains("Symlink target (not followed)") && link.contains("../outside"));
    assert!(
        git.conflict_preview(path, ConflictPreview::Theirs)
            .unwrap()
            .contains("Binary content")
    );
    set_stages(
        &repo,
        name,
        &[
            (1, "100644", &huge),
            (2, "100644", b"ours"),
            (3, "100644", b"theirs"),
        ],
    );
    let preview = git.conflict_preview(path, ConflictPreview::Base).unwrap();
    assert!(preview.contains("preview limit") && preview.len() < 512);
    set_stages(
        &repo,
        name,
        &[
            (2, "100644", b"invalid \xff"),
            (3, "160000", b"submodule pointer"),
        ],
    );
    assert!(
        git.conflict_preview(path, ConflictPreview::Ours)
            .unwrap()
            .contains("Non-UTF8")
    );
    assert!(
        git.conflict_preview(path, ConflictPreview::Theirs)
            .unwrap()
            .contains("Submodule commit")
    );
    assert!(
        git.conflict_preview(Path::new("../outside"), ConflictPreview::Base)
            .is_err()
    );
}

#[test]
fn rebase_side_labels_match_git_stages() {
    let repo = support::rebase_conflict();
    let mut app = App::new(repo.open()).unwrap();
    app.set_view(ViewMode::Conflicts);
    app.handle(Action::ToggleComparison);
    app.handle(Action::ToggleComparison);
    assert!(app.detail_text().contains("Ours is the rebased HEAD"));
    assert!(app.detail_text().contains("main first"));
    app.handle(Action::ToggleComparison);
    assert!(app.detail_text().contains("topic first"));
    repo.git(&["rebase", "--abort"]);
}
