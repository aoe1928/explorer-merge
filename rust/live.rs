//! Interactive tests use only newly created, verified test windows.
use crate::{desktop as ui, merge, shell::ShellTabs};
use std::{
    env, fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::*,
};

struct Fixture {
    shell: ShellTabs,
    root: PathBuf,
    windows: Vec<HWND>,
}
impl Fixture {
    fn new() -> Self {
        let root = env::temp_dir().join(format!(
            "ExplorerMerge-Rust-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        Self {
            root,
            shell: ShellTabs::connect().unwrap(),
            windows: vec![],
        }
    }
    fn paths(&self, h: HWND) -> Vec<String> {
        let mut paths: Vec<_> = self
            .shell
            .snapshot(&[h])
            .unwrap_or_default()
            .into_iter()
            .map(|(_, t)| t.path.to_string())
            .collect();
        paths.sort();
        paths
    }
    fn open(&mut self, name: &str) -> HWND {
        let path = self.root.join(name);
        fs::create_dir_all(&path).unwrap();
        let before = ui::windows().unwrap();
        let _child = Command::new("explorer.exe")
            .raw_arg(format!("/n,\"{}\"", path.display()))
            .spawn()
            .unwrap();
        let timer = Instant::now();
        while timer.elapsed() < Duration::from_secs(12) {
            ui::pause();
            for h in ui::windows()
                .unwrap()
                .into_iter()
                .filter(|h| !before.contains(h))
            {
                if ui::tabs(h).len() == 1 && self.paths(h) == [path.to_string_lossy()] {
                    self.windows.push(h);
                    return h;
                }
            }
        }
        panic!("Could not isolate a new Explorer test frame for {name}")
    }
    fn run(&self, handles: &[HWND], frontmost: bool, fail_after: Option<usize>) -> merge::Stats {
        for &h in handles {
            assert!(self.windows.contains(&h));
            assert!(self.owned(h));
        }
        let mut stats = merge::Stats::default();
        let result = merge::run(
            &self.shell,
            handles,
            frontmost,
            &mut stats,
            &mut |already| {
                if Some(already) == fail_after {
                    Err("injected failure")
                } else {
                    Ok(())
                }
            },
        );
        if fail_after.is_some() {
            assert_eq!(result, Err("injected failure"))
        } else {
            result.unwrap();
        }
        stats
    }
    fn owned(&self, h: HWND) -> bool {
        let paths = self.paths(h);
        !paths.is_empty()
            && paths.len() == ui::tabs(h).len()
            && paths
                .iter()
                .all(|p| PathBuf::from(p).starts_with(&self.root))
    }
    fn expect_paths(&self, h: HWND, names: &[&str]) {
        let mut expected: Vec<_> = names
            .iter()
            .map(|n| self.root.join(n).to_string_lossy().into_owned())
            .collect();
        expected.sort();
        assert_eq!(ui::tabs(h).len(), expected.len());
        assert_eq!(self.paths(h), expected);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let timer = Instant::now();
        let mut posted = vec![];
        while timer.elapsed() < Duration::from_secs(6)
            && self.windows.iter().copied().any(ui::exists)
        {
            for &h in &self.windows {
                if ui::exists(h)
                    && !posted.contains(&h)
                    && self.owned(h)
                    && ui::request_close(h).is_ok()
                {
                    posted.push(h);
                }
            }
            ui::pause();
        }
        if self.windows.iter().copied().any(ui::exists) {
            eprintln!("Could not verify or close a test window");
            return;
        }
        if let Ok(entries) = fs::read_dir(&self.root) {
            for entry in entries.flatten() {
                let _ = fs::remove_dir(entry.path());
            }
        }
        let _ = fs::remove_dir(&self.root);
    }
}

#[test]
#[ignore = "requires interactive Windows Explorer"]
fn multi_tab() {
    let _session = ui::Session::start()
        .unwrap()
        .expect("Explorer Merge is already running");
    let mut f = Fixture::new();
    let a = f.open("A");
    let b = f.open("B");
    let special = "日本語 # 100% & space";
    let c = f.open(special);
    let duplicate = f.open("A");
    let outsider = f.open("Excluded");
    unsafe {
        let _ = ShowWindow(b, SW_SHOWMAXIMIZED);
    }
    let first = f.run(&[b, c], true, None);
    assert_eq!((first.copied, first.closed, first.skipped), (1, 1, 0));
    assert!(!ui::exists(c));
    f.expect_paths(b, &["B", special]);
    let second = f.run(&[a, b, duplicate], false, None);
    assert_eq!((second.copied, second.closed, second.skipped), (2, 2, 0));
    assert!(!ui::exists(a) && !ui::exists(duplicate));
    f.expect_paths(b, &["A", "B", special, "A"]);
    f.expect_paths(outsider, &["Excluded"]);
    assert_eq!(f.run(&[b], false, None).copied, 0);
    // Explicit frontmost overrides a larger source, exercising a multi-tab copy.
    let last = f.run(&[outsider, b], true, None);
    assert_eq!((last.copied, last.closed, last.skipped), (4, 1, 0));
    f.expect_paths(outsider, &["Excluded", "A", "A", "B", special]);
    unsafe {
        let mut area = RECT::default();
        let mut rect = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .unwrap();
        GetWindowRect(outsider, &mut rect).unwrap();
        assert!(!IsZoomed(outsider).as_bool() && !IsIconic(outsider).as_bool());
        assert!(
            (rect.left + rect.right - area.left - area.right).abs() <= 3
                && (rect.top + rect.bottom - area.top - area.bottom).abs() <= 3
        );
    }
}
#[test]
#[ignore = "requires interactive Windows Explorer"]
fn interrupted() {
    let _session = ui::Session::start()
        .unwrap()
        .expect("Explorer Merge is already running");
    for n in [0, 1] {
        let mut f = Fixture::new();
        let dest = f.open("Destination");
        let one = f.open("One");
        let two = f.open("Two");
        unsafe {
            let _ = ShowWindow(dest, SW_SHOWMAXIMIZED);
        }
        let result = f.run(&[dest, one, two], false, Some(n));
        assert_eq!((result.closed, result.skipped), (n, 2 - n));
        if n == 0 {
            f.expect_paths(one, &["One"])
        } else {
            assert!(!ui::exists(one))
        }
        f.expect_paths(two, &["Two"]);
        assert!(unsafe { IsZoomed(dest).as_bool() && !IsIconic(dest).as_bool() });
    }
}

#[test]
#[ignore = "requires interactive Windows Explorer"]
fn benchmark() {
    let _session = ui::Session::start()
        .unwrap()
        .expect("Explorer Merge is already running");
    let mut f = Fixture::new();
    let mut handles = Vec::new();
    let names = ["One", "Two", "Three", "Four", "Five", "Six"];
    for name in names {
        let path = f.root.join(name);
        fs::create_dir(&path).unwrap();
        for i in 0..100 {
            fs::write(path.join(format!("File-{i}.txt")), b"test").unwrap();
        }
        handles.push(f.open(name));
    }
    for &h in &handles {
        assert!(f.owned(h));
    }
    let mut stats = merge::Stats::default();
    let start = Instant::now();
    merge::run(&f.shell, &handles, false, &mut stats, &mut |_| Ok(())).unwrap();
    let elapsed = start.elapsed();
    assert_eq!((stats.copied, stats.closed, stats.skipped), (5, 5, 0));
    f.expect_paths(handles[0], &names);
    assert!(handles[1..].iter().all(|&h| !ui::exists(h)));
    println!(
        "Six windows, 100 files each, merge only: {} ms",
        elapsed.as_millis()
    );
    for name in names {
        let path = f.root.join(name);
        for i in 0..100 {
            let file = path.join(format!("File-{i}.txt"));
            if fs::read(&file).is_ok_and(|bytes| bytes == b"test") {
                let _ = fs::remove_file(file);
            }
        }
    }
}
