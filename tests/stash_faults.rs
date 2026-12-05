mod support;
use git_wirdo::{
    git::{GitRunner, ProcessRunner, Repository},
    process::{Control, controlled},
};
use std::{
    path::PathBuf,
    process::{Command, Output},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};
use support::TestRepo;

#[derive(Debug, Default)]
struct Progress {
    stored: bool,
    restored: bool,
    deletes: usize,
}
#[derive(Debug)]
struct Fault {
    root: PathBuf,
    point: String,
    kind: String,
    armed: AtomicBool,
    state: Mutex<Progress>,
    control: Arc<Control>,
}
impl Fault {
    fn trigger(&self) -> anyhow::Result<()> {
        println!("FAULT_POINT_REACHED: {}", self.point);
        match self.kind.as_str() {
            "crash" => std::process::exit(86),
            "cancel" => {
                self.control.cancel();
                Ok(())
            }
            #[cfg(target_os = "macos")]
            "disk-full" => {
                use std::{io::Write, os::unix::fs::MetadataExt};
                let mount = PathBuf::from(
                    std::env::var_os("WIRDO_FAULT_VOLUME").expect("isolated mount required"),
                )
                .canonicalize()?;
                anyhow::ensure!(
                    self.root.canonicalize()?.starts_with(&mount)
                        && mount != std::path::Path::new("/"),
                    "refuse non-fixture filesystem"
                );
                anyhow::ensure!(
                    std::fs::metadata(&mount)?.dev()
                        != std::fs::metadata(std::env::temp_dir())?.dev(),
                    "refuse filling the host filesystem"
                );
                let mut fill = std::fs::File::create(self.root.join(".git/space-fill"))?;
                let data = vec![0xa5; 4096];
                let mut chunk = data.len();
                let mut total = 0;
                loop {
                    anyhow::ensure!(
                        total < 96 * 1024 * 1024,
                        "isolated fill exceeded safety cap"
                    );
                    match fill.write_all(&data[..chunk]) {
                        Ok(()) => total += chunk,
                        Err(error) if error.raw_os_error() == Some(libc::ENOSPC) => {
                            if chunk == 1 {
                                println!("ENOSPC_PROVEN");
                                break;
                            }
                            chunk /= 2;
                        }
                        Err(error) => return Err(error.into()),
                    }
                }
                Ok(())
            }
            "lock" => {
                std::fs::write(self.root.join(".git/index.lock"), b"fixture lock")?;
                Ok(())
            }
            #[cfg(unix)]
            "permission" => {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(
                    self.root.join("selected"),
                    std::fs::Permissions::from_mode(0o555),
                )?;
                Ok(())
            }
            _ => anyhow::bail!("injected failure at {}", self.point),
        }
    }
}
impl GitRunner for Fault {
    fn output(&self, command: &mut Command, input: Option<&[u8]>) -> anyhow::Result<Output> {
        let args: Vec<_> = command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let store = args.windows(2).any(|a| a == ["stash", "store"]);
        let restore = args.iter().any(|a| a == "restore");
        let checkpoint = args
            .windows(3)
            .any(|a| a == ["rev-parse", "--verify", "HEAD"]);
        let mut state = self.state.lock().unwrap();
        let armed = self.armed.load(Ordering::SeqCst);
        if armed && state.restored && checkpoint {
            state.deletes += 1;
        }
        let before = armed
            && match self.point.as_str() {
                "before-store" => store,
                "before-restore" => restore,
                "before-first-delete" => checkpoint && state.restored && state.deletes == 1,
                "after-first-delete" => checkpoint && state.restored && state.deletes == 2,
                _ => false,
            };
        if before {
            self.trigger()?;
        }
        let output = ProcessRunner.output(command, input)?;
        if output.status.success() {
            if store {
                state.stored = true;
            }
            if restore {
                state.restored = true;
            }
            if armed
                && ((self.point == "after-store" && store)
                    || (self.point == "after-restore" && restore))
            {
                self.trigger()?;
            }
        }
        Ok(output)
    }
}

// Spawned by the parent tests: abrupt exit exercises real process loss without
// terminating the test runner or relying on unwinding/destructor cleanup.
#[test]
fn fault_child() {
    let Some(root) = std::env::var_os("WIRDO_FAULT_ROOT") else {
        return;
    };
    let control = Arc::new(Control::default());
    let runner = Arc::new(Fault {
        root: root.into(),
        point: std::env::var("WIRDO_FAULT_POINT").unwrap(),
        kind: std::env::var("WIRDO_FAULT_KIND").unwrap(),
        armed: AtomicBool::new(false),
        state: Mutex::default(),
        control: control.clone(),
    });
    let git = Repository::open_with(&runner.root, runner.clone()).unwrap();
    let files = git
        .load_state()
        .unwrap()
        .files
        .into_iter()
        .filter(|f| f.path != std::path::Path::new("other"))
        .collect::<Vec<_>>();
    let request = git.prepare_stash_files(&files).unwrap();
    runner.armed.store(true, Ordering::SeqCst);
    let result = controlled(control.clone(), control.generation(), || {
        git.save_stash_files(&request, "recover fault")
    });
    assert!(result.is_err(), "fault boundary was not reached");
    println!("EXPECTED_FAILURE: {:#}", result.unwrap_err());
}

fn verify(kind: &str, point: &str) {
    let repo = TestRepo::new();
    repo.write("selected.txt", "base\n");
    repo.write("other", "base other\n");
    repo.commit_all("base");
    repo.write("selected.txt", "staged\n");
    repo.write("other", "other staged\n");
    repo.git(&["add", "--all"]);
    repo.write("selected.txt", "working\n");
    repo.write("other", "other working\n");
    repo.write("selected/u1", "untracked one\n");
    repo.write("selected/u2", "untracked two\n");
    let head = repo.git(&["rev-parse", "HEAD"]);
    let refs = repo.git(&["show-ref"]);
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "fault_child", "--nocapture"])
        .env("WIRDO_FAULT_ROOT", &repo.path)
        .env("WIRDO_FAULT_KIND", kind)
        .env("WIRDO_FAULT_POINT", point)
        .output()
        .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            repo.path.join("selected"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let _ = std::fs::remove_file(repo.path.join(".git/index.lock"));
    assert!(
        String::from_utf8_lossy(&output.stdout).contains(&format!("FAULT_POINT_REACHED: {point}")),
        "fault was not reached: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    if kind == "crash" {
        assert_eq!(output.status.code(), Some(86));
    } else {
        assert!(
            output.status.success(),
            "{kind}/{point}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
    assert_eq!(repo.git(&["rev-parse", "HEAD"]), head);
    assert_eq!(repo.git(&["show", ":other"]), "other staged\n");
    assert_eq!(
        std::fs::read_to_string(repo.path.join("other")).unwrap(),
        "other working\n"
    );
    let stashes = repo.open().stashes().unwrap();
    if point == "before-store" {
        assert!(stashes.is_empty());
        assert_eq!(repo.git(&["show-ref"]), refs);
        assert_eq!(repo.git(&["show", ":selected.txt"]), "staged\n");
        assert_eq!(
            std::fs::read_to_string(repo.path.join("selected.txt")).unwrap(),
            "working\n"
        );
        assert!(repo.path.join("selected/u1").exists() && repo.path.join("selected/u2").exists());
    } else {
        assert_eq!(stashes.len(), 1);
        assert_eq!(repo.git(&["show", "stash@{0}:selected.txt"]), "working\n");
        assert_eq!(repo.git(&["show", "stash@{0}^2:selected.txt"]), "staged\n");
        assert_eq!(
            repo.git(&["show", "stash@{0}^3:selected/u1"]),
            "untracked one\n"
        );
        assert_eq!(
            repo.git(&["show", "stash@{0}^3:selected/u2"]),
            "untracked two\n"
        );
        assert_eq!(repo.git(&["show", "stash@{0}:other"]), "base other\n");
        assert_eq!(repo.git(&["show", "stash@{0}^2:other"]), "base other\n");
    }
    if point == "after-first-delete" {
        assert!(!repo.path.join("selected/u1").exists());
        assert!(repo.path.join("selected/u2").exists());
    }
    if kind == "permission" {
        assert!(
            String::from_utf8_lossy(&output.stdout)
                .to_lowercase()
                .contains("permission denied"),
            "OS must enforce the permission failure"
        );
        assert!(repo.path.join("selected/u1").exists() && repo.path.join("selected/u2").exists());
    }
    if kind != "crash" {
        assert!(
            !std::fs::read_dir(repo.path.join(".git")).unwrap().any(|e| e
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("git-wirdo-stash-"))
        );
    }
}

#[test]
fn selected_stash_survives_errors_cancellation_and_abrupt_exit_at_cleanup_boundaries() {
    for kind in ["error", "cancel", "crash"] {
        for point in [
            "before-store",
            "after-store",
            "before-restore",
            "after-restore",
            "before-first-delete",
            "after-first-delete",
        ] {
            verify(kind, point);
        }
    }
}

#[test]
fn real_git_index_lock_failure_keeps_the_recoverable_copy() {
    verify("lock", "before-restore");
}

#[cfg(unix)]
#[test]
fn real_unlink_permission_failure_keeps_both_untracked_backups() {
    verify("permission", "before-first-delete");
}
