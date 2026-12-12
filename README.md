# Explorer Merge

[日本語](README.ja.md)

**Too many File Explorer windows? One click. One window.**

A small, free Windows 11 utility that reopens the tabs from separate File Explorer windows in one native tabbed window, then closes the verified source windows.

The Rust edition runs as a single Windows executable. No installer, background service or additional runtime is required. The code and documentation use the MIT license.

<img src="assets/ExplorerMerge-character.png" width="160" alt="Explorer Merge character holding a folder">

[紹介ページ / App page](https://www.aoe1928.com/apps/)

### Use

Download and extract the ZIP from [Releases](https://github.com/aoe1928/explorer-merge/releases/latest). Run `ExplorerMerge.exe` whenever your Explorer windows have multiplied. To make this a taskbar button, right-click the executable, choose **Show more options → Pin to taskbar** (menu placement varies). Keep the executable at the same path after pinning.

The v0.4.0 x64 build requires Windows 11 22H2 or later with native Explorer tabs. Runs as a normal user and exits after merging. Minimized windows on the current virtual desktop are included. Windows on other desktops are excluded.

By default, the eligible window with the most tabs stays open. Ties favor the frontmost window. With 10, 1 and 1 tabs, only two folders need reopening. To keep the frontmost eligible window as in earlier versions, use `ExplorerMerge.exe --frontmost`. The merged window is centered at normal size on the primary display.

### What is preserved?

Folder locations and duplicate tabs are preserved. The tool reopens each location. Navigation history, selected files, scroll positions and tab order are not preserved. Wait for the operation to finish before interacting with Explorer.

Every source window must have a complete readable tab snapshot. Each new tab's location is checked before the source frame is closed, and source tabs are checked again for changes. An uncertain result stops processing and leaves remaining source windows open. New tabs may remain after a failure. These checks reduce the risk of losing locations. Simultaneous changes can still interfere.

Some shell namespaces, loading folders, unavailable network locations, Explorer extensions and future Windows builds may be unsupported. Tab creation uses an undocumented Explorer command. No `explorer.exe` processes are terminated, and no global keyboard input is injected.

### Rust edition (v0.4.0)

Typed Shell interfaces reduce startup overhead. When a new tab appears, the program checks the Shell registration count before searching for its handle. If another window closes at the same time, the search resumes after a short delay. The count is only a hint. Each tab must still match the expected handle, window and folder.

After all copies load, each source is checked again immediately before requesting its closure. The program waits for closed windows together. If a later check fails, requests already sent can still finish. A source that refuses to close may remain alongside its copies.

The destination is temporarily minimized during merging and centered at normal size on the current primary display after a successful merge. Its previous display state is restored after failure. The program caches tab COM objects, navigates as soon as a new tab is registered instead of waiting for Home to finish loading, overlaps folder loads, and verifies only relevant locations. It no longer repeatedly reads every folder in every Explorer window while polling. Location checks before closing source windows remain in place.

Slow storage, network folders and Explorer extensions can affect completion time.

### Measured performance

On one Windows 11 25H2 PC, we merged six local windows with 100 text files each. Each cell shows the median of three runs from process start to exit, using explicit window handles and XML reporting. Every run preserved all six locations and closed the five source windows.

| Test session | C# v0.2.2 | C# v0.3.0 | Rust v0.4.0 |
| --- | ---: | ---: | ---: |
| C# optimizations | 6.19 s | 5.35 s | — |
| Rust comparison | — | 5.13 s | **4.89 s** |

The median fell by about **21%** from the first local v0.2.2 measurement to v0.4.0 across sessions. In the same session, Rust took **4.7%** less time than C# v0.3.0. The ranges overlapped, and C# was faster in one run. Both C# builds were local development versions.

Tests also covered a four-tab source, duplicate paths, Japanese and special characters, centering, scope restrictions and interruption before or after the first close request. Network shares and concurrent user actions remain untested.

### Build and test

```powershell
.\Build.ps1
.\Test.ps1
# Opens and closes only test-created Explorer windows; requires an interactive desktop:
.\Test.ps1 -Integration
# Six test windows with 100 files per folder; measures merge time only:
.\Test.ps1 -Benchmark
```

Build with stable Rust and Cargo on Windows. For MSVC, install the C++ build tools and Windows SDK. GNU builds need a MinGW linker, windres and ar. The first build fetches the locked dependencies. Build.cmd runs Build.ps1 and creates dist/ExplorerMerge.exe. The executable is unsigned. CI builds and runs unit tests. Desktop tests require an interactive session. The archived C# implementation can be built and tested separately with the -Legacy switch, which writes to dist/legacy.

The character icon is based on original artwork by aoe1928, adapted with image generation. `tools/PackIcon.ps1` packages the selected PNG into the multi-resolution ICO used by the build; the original geometric icon is retained in `assets/ExplorerMerge.ico`.

Diagnostic options (intended for development):

```text
ExplorerMerge.exe --inspect snapshot.xml
ExplorerMerge.exe --windows 123456,234567 --report result.xml
```

`--inspect` explicitly exports local folder paths and window handles. Do not upload this file without reviewing it. Normal execution writes no diagnostic files and sends nothing over the network. `--windows` limits merging to the specified current, eligible window handles, using the first eligible handle as the destination. Add `--most-tabs` to choose by tab count within that list. Exit code 0 means success or no work, 1 means invalid input or a fatal error, and 2 means a partial or skipped operation.

### Contributing

Please include your Windows build and a reproduction using non-private test folders. Do not attach personal folder snapshots. Run the policy tests and, for tab-management changes, the interactive integration tests.

### Implementation references

- [Microsoft: IShellBrowser](https://learn.microsoft.com/windows/win32/api/shobjidl_core/nn-shobjidl_core-ishellbrowser)
- [Microsoft: SHGetIDListFromObject](https://learn.microsoft.com/windows/win32/api/shlobj_core/nf-shlobj_core-shgetidlistfromobject)
- [ExplorerTabUtility](https://github.com/w4po/ExplorerTabUtility): reference for the shell-browser service identifier and the Explorer new-tab command. Explorer Merge has an independent, one-shot implementation.

## License

The [MIT license](LICENSE) covers the code and documentation. Images, characters, icons and logos, including artwork embedded in the executable, are excluded. See [asset terms](assets/LICENSE.md) and [third-party notices](THIRD-PARTY-NOTICES.txt).
