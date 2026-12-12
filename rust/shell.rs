use crate::{desktop, Result};
use std::cell::Cell;
use windows::{
    core::{Interface, BSTR, VARIANT},
    Win32::{
        Foundation::HWND,
        System::{Com::*, Variant::InitVariantFromBuffer},
        UI::Shell::*,
    },
};

pub struct ShellTabs {
    windows: IShellWindows,
    pub reads: Cell<usize>,
}

pub struct Tab {
    pub handle: HWND,
    browser: IWebBrowser2,
}
pub struct Original {
    pub tab: Tab,
    pub path: BSTR,
    pub target: VARIANT,
}

impl ShellTabs {
    pub fn connect() -> Result<Self> {
        let shell: IShellDispatch = unsafe { CoCreateInstance(&Shell, None, CLSCTX_ALL) }
            .map_err(|_| "Cannot reach the Windows Shell.")?;
        let windows = unsafe { shell.Windows().and_then(|w| w.cast()) }
            .map_err(|_| "Cannot reach the Explorer window list.")?;
        Ok(Self {
            windows,
            reads: Cell::new(0),
        })
    }
    pub fn count(&self) -> Result<i32> {
        unsafe { self.windows.Count() }.map_err(|_| "Cannot count Explorer tabs.")
    }
    fn at(&self, index: i32) -> windows::core::Result<Tab> {
        unsafe {
            let object = self.windows.Item(&VARIANT::from(index))?;
            let provider: IServiceProvider = object.cast()?;
            let shell: IShellBrowser = provider.QueryService(&IShellBrowser::IID)?;
            Ok(Tab {
                handle: shell.GetWindow()?,
                browser: object.cast()?,
            })
        }
    }
    pub fn find(&self, handle: HWND, count: i32) -> Option<Tab> {
        (0..count)
            .rev()
            .filter_map(|i| self.at(i).ok())
            .find(|t| t.handle == handle)
    }
    pub fn snapshot(&self, owners: &[HWND]) -> Result<Vec<(HWND, Original)>> {
        let mut out = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for index in 0..self.count()? {
            let Ok(tab) = self.at(index) else { continue };
            let h = tab.handle;
            let frame = desktop::parent(h);
            if !owners.contains(&frame) || !desktop::is_tab(h) || !seen.insert(h.0) {
                continue;
            }
            let Some((path, item)) = self.read(&tab) else {
                continue;
            };
            if let Some(target) = target(&item) {
                out.push((frame, Original { tab, path, target }));
            }
        }
        Ok(out)
    }
    fn read(&self, tab: &Tab) -> Option<(BSTR, FolderItem)> {
        // A missing interface or a busy view makes the tab ineligible.
        unsafe {
            if tab.browser.Busy().ok()?.0 != 0 {
                return None;
            }
            self.reads.set(self.reads.get() + 1);
            let folder = tab
                .browser
                .Document()
                .ok()?
                .cast::<IShellFolderViewDual>()
                .ok()?
                .Folder()
                .ok()?;
            let item = folder.cast::<Folder2>().ok()?.Self_().ok()?;
            let path = item.Path().ok()?;
            (!path.is_empty()).then_some((path, item))
        }
    }
    pub fn matches(&self, frame: HWND, tab: &Tab, path: &BSTR) -> bool {
        desktop::parent(tab.handle) == frame
            && desktop::is_tab(tab.handle)
            && self
                .read(tab)
                .is_some_and(|(actual, _)| actual.as_wide() == path.as_wide())
    }
}

impl Tab {
    pub fn navigate(&self, target: &VARIANT) -> Result<()> {
        // Supply real, empty VARIANTs for the four optional COM parameters.
        let empty = VARIANT::default();
        unsafe {
            self.browser.Navigate2(
                target,
                Some(&empty),
                Some(&empty),
                Some(&empty),
                Some(&empty),
            )
        }
        .map_err(|_| "Explorer could not open a folder.")
    }
}

fn target(item: &FolderItem) -> Option<VARIANT> {
    // Copy the PIDL into a byte array, so Explorer never parses a URL.
    unsafe {
        let pidl = SHGetIDListFromObject(item).ok()?;
        if pidl.is_null() {
            return None;
        }
        let size = ILGetSize(Some(pidl));
        let value = if (2..=1048576).contains(&size) {
            InitVariantFromBuffer(pidl.cast(), size).ok()
        } else {
            None
        };
        CoTaskMemFree(Some(pidl.cast()));
        value
    }
}
