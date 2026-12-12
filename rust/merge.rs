use crate::{
    desktop as ui,
    shell::{Original, ShellTabs, Tab},
    Result,
};
use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};
use windows::Win32::Foundation::HWND;

const CHANGED: &str = "Explorer tabs changed during the merge. Unprocessed windows were kept open.";
#[derive(Default)]
pub struct Stats {
    pub closed: usize,
    pub copied: usize,
    pub skipped: usize,
}
struct Frame {
    handle: HWND,
    tabs: Vec<Original>,
}
impl Frame {
    fn unchanged(&self, shell: &ShellTabs) -> bool {
        ui::visible(self.handle)
            && self
                .tabs
                .iter()
                .all(|t| shell.matches(self.handle, &t.tab, &t.path))
            && same_handles(
                &ui::tabs(self.handle),
                self.tabs.iter().map(|t| t.tab.handle),
            )
    }
}

fn same_handles(actual: &[HWND], expected: impl Iterator<Item = HWND>) -> bool {
    let mut ids: HashSet<_> = expected.map(|id| id.0).collect();
    !actual.is_empty() && actual.len() == ids.len() && actual.iter().all(|id| ids.remove(&id.0))
}
fn destination(counts: impl Iterator<Item = usize>, frontmost: bool) -> usize {
    let mut best = 0;
    let mut largest = 0;
    for (i, n) in counts.enumerate() {
        if n > largest {
            best = i;
            largest = n;
        }
        if frontmost {
            break;
        }
    }
    best
}

pub fn select(visible: Vec<HWND>, requested: Option<&[HWND]>) -> Vec<HWND> {
    match requested {
        None => visible,
        Some(ids) => ids
            .iter()
            .copied()
            .filter(|id| visible.contains(id))
            .collect(),
    }
}

struct Destination {
    handle: HWND,
    expected: Vec<HWND>,
}
impl Destination {
    fn check(&self) -> Result<Vec<HWND>> {
        let actual = ui::tabs(self.handle);
        if !ui::visible(self.handle) || !same_handles(&actual, self.expected.iter().copied()) {
            return Err(CHANGED);
        }
        Ok(actual)
    }
    fn open(&mut self, shell: &ShellTabs, source: &Original) -> Result<Tab> {
        let registered = shell.count()?;
        let before = self.check()?;
        ui::request_tab(before[0])?;
        let started = Instant::now();
        let mut added = None;
        while started.elapsed() < Duration::from_secs(8) {
            let now = ui::tabs(self.handle);
            if now.len() > before.len() + 1 || !before.iter().all(|t| now.contains(t)) {
                return Err(CHANGED);
            }
            match now.into_iter().find(|id| !self.expected.contains(id)) {
                Some(id) => {
                    if added.is_some_and(|previous| previous != id) {
                        return Err(CHANGED);
                    }
                    added = Some(id);
                    // The frame exposes the new HWND before ShellWindows registers it.
                    // A concurrent close can mask the increase. Count never proves identity.
                    let count = shell.count()?;
                    if count > registered || started.elapsed() >= Duration::from_millis(800) {
                        if let Some(tab) = shell.find(id, count) {
                            self.expected.push(id);
                            self.check()?;
                            tab.navigate(&source.target)?;
                            return Ok(tab);
                        }
                    }
                }
                None if added.is_some() => return Err(CHANGED),
                None => {}
            }
            ui::pause();
        }
        Err("Explorer did not register a new tab in time.")
    }
}

struct Copy<'a> {
    original: &'a Original,
    tab: Tab,
    verified: bool,
}
struct Group<'a> {
    source: &'a Frame,
    copies: Vec<Copy<'a>>,
}

fn prepare_and_close(
    shell: &ShellTabs,
    dest: &mut Destination,
    sources: &[Frame],
    stats: &mut Stats,
    closing: &mut Vec<HWND>,
    before_close: &mut impl FnMut(usize) -> Result<()>,
) -> Result<()> {
    let mut groups = Vec::with_capacity(sources.len());
    for source in sources {
        if !source.unchanged(shell) {
            return Err(CHANGED);
        }
        let mut copies = Vec::with_capacity(source.tabs.len());
        for original in &source.tabs {
            let tab = dest.open(shell, original)?;
            copies.push(Copy {
                original,
                tab,
                verified: false,
            });
        }
        groups.push(Group { source, copies });
    }
    // Allow folder loads to overlap. Nothing can close until all locations match.
    let wait = Instant::now();
    loop {
        let mut ready = true;
        for copy in groups
            .iter_mut()
            .flat_map(|g| &mut g.copies)
            .filter(|c| !c.verified)
        {
            if shell.matches(dest.handle, &copy.tab, &copy.original.path) {
                copy.verified = true;
                stats.copied += 1;
            } else {
                ready = false;
            }
        }
        if ready {
            break;
        }
        if wait.elapsed() >= Duration::from_secs(12) {
            return Err("Could not verify new tabs. All source windows were kept open.");
        }
        ui::pause();
    }
    for group in &groups {
        before_close(closing.len())?;
        if !group
            .copies
            .iter()
            .all(|c| shell.matches(dest.handle, &c.tab, &c.original.path))
            || !group.source.unchanged(shell)
        {
            return Err(CHANGED);
        }
        dest.check()?;
        ui::request_close(group.source.handle)?;
        closing.push(group.source.handle);
    }
    Ok(())
}

pub fn run(
    shell: &ShellTabs,
    handles: &[HWND],
    frontmost: bool,
    stats: &mut Stats,
    before_close: &mut impl FnMut(usize) -> Result<()>,
) -> Result<()> {
    if handles.len() < 2 {
        return Ok(());
    }
    let mut groups: HashMap<_, Vec<Original>> = HashMap::new();
    for (owner, tab) in shell.snapshot(handles)? {
        groups.entry(owner.0).or_default().push(tab);
    }
    let mut frames = Vec::new();
    for &handle in handles {
        let tabs = groups.remove(&handle.0).unwrap_or_default();
        if same_handles(&ui::tabs(handle), tabs.iter().map(|t| t.tab.handle)) {
            frames.push(Frame { handle, tabs });
        } else {
            stats.skipped += 1;
        }
    }
    if frames.len() < 2 {
        return Ok(());
    }
    let index = destination(frames.iter().map(|f| f.tabs.len()), frontmost);
    let target = frames.remove(index);
    let mut dest = Destination {
        handle: target.handle,
        expected: target.tabs.iter().map(|t| t.tab.handle).collect(),
    };
    dest.check()?;
    let restore = ui::Restore::minimize(dest.handle)?;
    let mut closing = Vec::with_capacity(frames.len());
    let result = prepare_and_close(shell, &mut dest, &frames, stats, &mut closing, before_close);
    // Drain already-posted requests even if a later check failed.
    let timer = Instant::now();
    while closing.iter().copied().any(ui::exists) && timer.elapsed() < Duration::from_secs(5) {
        ui::pause();
    }
    stats.closed = closing.iter().filter(|&&h| !ui::exists(h)).count();
    stats.skipped += frames.len() - stats.closed;
    result?;
    if stats.closed != frames.len() {
        return Err("Explorer kept a source window open.");
    }
    dest.check()?;
    restore.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn h(n: usize) -> HWND {
        HWND(n as _)
    }
    #[test]
    fn prefers_most_tabs_and_breaks_ties_by_order() {
        assert_eq!(destination([1, 5, 5, 3].into_iter(), false), 1);
        assert_eq!(destination([1, 5, 5, 3].into_iter(), true), 0);
    }
    #[test]
    fn rejects_missing_extra_and_repeated_handles() {
        let original = [h(1), h(2)];
        assert!(same_handles(&[h(2), h(1)], original.into_iter()));
        for actual in [
            &[][..],
            &[h(1)],
            &[h(1), h(1)],
            &[h(1), h(2), h(3)],
            &[h(1), h(3)],
        ] {
            assert!(!same_handles(actual, original.into_iter()));
        }
    }
    #[test]
    fn explicit_scope_never_expands() {
        let windows = vec![h(1), h(2), h(3)];
        assert_eq!(
            select(windows.clone(), Some(&[h(3), h(4), h(2)])),
            vec![h(3), h(2)]
        );
        assert!(select(windows, Some(&[h(4)])).is_empty());
    }
}
