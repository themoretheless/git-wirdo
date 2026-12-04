//! Local process/terminal probes. No timing thresholds belong in CI.
use git_wirdo::{
    app::{Action, App},
    git::Repository,
    keys::{KeyCode, KeyEvent, KeyModifiers},
    process::{Control, controlled, output},
};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
#[cfg(unix)]
#[path = "../tests/support/mod.rs"]
mod support;

fn samples(name: &str, mut run: impl FnMut() -> f64) {
    let count = std::env::var("WIRDO_BENCH_SAMPLES")
        .ok()
        .map(|s| s.parse::<usize>().unwrap())
        .unwrap_or(15);
    assert!((3..=31).contains(&count));
    run(); // Explicit warmup; fresh-process probes still spawn a new process each time.
    let values: Vec<_> = (0..count).map(|_| run()).collect();
    let mut ordered = values.clone();
    ordered.sort_by(f64::total_cmp);
    println!(
        "{}",
        serde_json::json!({"probe":name,"samples_ms":values,"median_ms":ordered[count/2],"p95_ms":ordered[(count*95).div_ceil(100)-1],"warmups":1})
    );
}
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}
fn measure(name: &str, mut run: impl FnMut()) {
    samples(name, || {
        let t = Instant::now();
        run();
        ms(t)
    });
}

#[cfg(unix)]
fn terminal_probes(root: &Path, binary: &Path) {
    use support::terminal::TerminalFixture;
    samples("fresh_process_ready_frame", || {
        let t = Instant::now();
        let mut terminal = TerminalFixture::spawn(binary, root);
        let elapsed = ms(t);
        terminal.quit();
        elapsed
    });
    let mut terminal = TerminalFixture::spawn(binary, root);
    terminal.key(b"\\", "Name filter");
    samples("filter_key_to_frame", || {
        terminal.key(b"\x15", "Name filter");
        let t = Instant::now();
        terminal.key(b"z", "Filter: z");
        ms(t)
    });
    terminal.key(b"\r", "View: Files");
    samples("fixed_large_diff_open_key_to_frame", || {
        terminal.key(b"\\", "Name filter");
        terminal.key(b"\x15", "Name filter");
        terminal.field("file-00000", "Filter: file-00000");
        terminal.key(b"\\", "Name filter");
        terminal.key(b"\x15", "Name filter");
        terminal.key(b"zz-large-detail", "Filter: zz-large-detail");
        let t = Instant::now();
        terminal.key(b"\r", "View: Files");
        terminal.wait(|screen| screen.contains("base line"));
        ms(t)
    });
    fn scroll(terminal: &mut TerminalFixture) -> f64 {
        fn visible(screen: &str) -> Vec<String> {
            screen
                .lines()
                .filter(|line| line.contains("base line") || line.contains("pending line"))
                .map(str::to_owned)
                .collect()
        }
        let before = visible(&terminal.screen());
        let t = Instant::now();
        terminal.key(b"\x1b[6~", "View: Files");
        terminal.wait(|screen| visible(screen) != before);
        ms(t)
    }
    samples("large_diff_scroll_key_to_frame", || scroll(&mut terminal));
    let rss = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &terminal.child_pid().to_string()])
        .output()
        .unwrap();
    assert!(rss.status.success());
    let rss: usize = String::from_utf8(rss.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    println!(
        "{}",
        serde_json::json!({"probe":"tui_large_diff_resident_memory","rss_kib":rss,"terminal_size":[32,200],"frame_poll_ms":10})
    );
    terminal.resize(24, 70);
    terminal.key(b"\x1b[5~", "View: Files");
    terminal.wait(|screen| screen.contains("base line") || screen.contains("pending line"));
    samples("narrow_large_diff_scroll_key_to_frame", || {
        scroll(&mut terminal)
    });
    terminal.quit();
}
fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|s| s == "--hold") {
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let root = Path::new(&args[1]);
    #[cfg(unix)]
    if let Some(binary) = args.get(2) {
        terminal_probes(root, Path::new(binary));
    }
    let repo = Repository::open(root).unwrap();
    measure("warm_app_construction", || {
        std::hint::black_box(App::new(repo.clone()).unwrap());
    });
    let mut app = App::new(repo.clone()).unwrap();
    app.set_history_window(3000, false);
    measure("refresh", || app.refresh().unwrap());
    let control = Arc::new(Control::default());
    measure("background_refresh", || {
        controlled(control.clone(), control.generation(), || {
            app.refresh().unwrap()
        })
    });
    let large = app
        .displayed_files()
        .iter()
        .position(|f| f.path == Path::new("zz-large-detail"))
        .unwrap();
    let small = app
        .displayed_files()
        .iter()
        .position(|f| f.path == Path::new("file-00000"))
        .unwrap();
    samples("open_fixed_large_diff", || {
        app.select(small);
        let t = Instant::now();
        app.select(large);
        assert!(!app.message_is_error());
        ms(t)
    });
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 24)).unwrap();
    samples("large_diff_first_render", || {
        let mut ui = git_wirdo::ui::Ui::default();
        let t = Instant::now();
        terminal.draw(|f| ui.draw(f, &app)).unwrap();
        ms(t)
    });
    let mut ui = git_wirdo::ui::Ui::default();
    measure("large_diff_warm_render", || {
        terminal.draw(|f| ui.draw(f, &app)).unwrap();
    });
    app.handle(Action::Search);
    app.handle_paste("pending line 29999");
    app.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    samples("large_diff_search", || {
        while app.detail_scroll() > 0 {
            app.handle(Action::PageUp);
        }
        let t = Instant::now();
        app.handle(Action::NextMatch);
        ms(t)
    });
    samples("cancel_to_exit", || {
        let control = Arc::new(Control::default());
        let c = control.clone();
        let generation = control.generation();
        let cancelled = Arc::new(Mutex::new(None));
        let stamp = cancelled.clone();
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(25));
            *stamp.lock().unwrap() = Some(Instant::now());
            c.cancel();
        });
        let result = controlled(control, generation, || {
            output(std::process::Command::new(std::env::current_exe().unwrap()).arg("--hold"))
        });
        let end = Instant::now();
        assert!(result.is_err());
        worker.join().unwrap();
        end.duration_since(cancelled.lock().unwrap().unwrap())
            .as_secs_f64()
            * 1000.0
    });
}
