using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using ExplorerMerge;

static class Tests
{
    static int checks;
    static void CloseTestWindows(IEnumerable<IntPtr> windows, string[] paths)
    {
        var owned = windows.Where(Native.IsWindow).ToArray();
        var pending = new HashSet<IntPtr>(owned);
        var timer = Stopwatch.StartNew();
        using (var check = new Merger())
        {
            while (owned.Any(Native.IsWindow) && timer.ElapsedMilliseconds < 5000)
            {
                // A just-restored test window can still be busy. Retry reads,
                // but never close a window whose complete set of paths is unknown.
                foreach (var hwnd in pending.Where(Native.IsWindow).ToArray())
                {
                    var tabs = check.Snapshot(new[] { hwnd }, false);
                    if (tabs.Count > 0 && tabs.Count == Native.Tabs(hwnd).Count && tabs.All(t => paths.Contains(t.Path)) &&
                        Native.PostMessage(hwnd, 0x112, new IntPtr(0xF060), IntPtr.Zero))
                        pending.Remove(hwnd);
                }
                Merger.Pause();
            }
        }
        if (owned.Any(Native.IsWindow)) Console.WriteLine("Some test windows could not be safely closed.");
    }
    static void Check(bool condition, string label)
    {
        if (!condition) throw new Exception("FAIL: " + label);
        checks++;
        Console.WriteLine("PASS: " + label);
    }
    static Tab T(long window, long handle, string path)
    {
        return new Tab { Window = new IntPtr(window), Handle = new IntPtr(handle), Path = path };
    }
    static void PolicyTests()
    {
        var source = new List<Tab> { T(1, 10, "A"), T(1, 11, "B") };
        var copies = new List<Tab> { T(2, 20, "A"), T(2, 21, "B") };
        var order = new[] { new IntPtr(2), new IntPtr(1) };
        var tied = source.Concat(copies).ToLookup(t => t.Window);
        var unequal = source.Concat(copies.Take(1)).ToLookup(t => t.Window);
        Check(MergePolicy.Destination(order, tied, true) == order[0], "Tie keeps frontmost window");
        Check(MergePolicy.Destination(order, unequal, true) == order[1], "Prefer most tabs to minimize reopened locations");
        Check(MergePolicy.Destination(order, unequal, false) == order[0], "Explicit order overrides tab count");
        Check(MergePolicy.SameTabs(source, source.AsEnumerable().Reverse().ToList()), "Source tab ordering does not affect verification");
        Check(!MergePolicy.SameTabs(source, new List<Tab> { T(1, 10, "A") }), "Missing source tab prevents closing");
        Check(!MergePolicy.SameTabs(source, new List<Tab> { T(1, 10, "A"), T(1, 11, "C") }), "Navigated source tab prevents closing");
        Check(!MergePolicy.SameTabs(source, new List<Tab> { T(1, 10, "A"), T(1, 11, "B"), T(1, 12, "C") }), "Added source tab prevents closing");
        Check(!MergePolicy.SameTabs(new List<Tab>(), new List<Tab>()), "Empty snapshot never authorizes closing");
        Check(MergePolicy.CopiesMatch(source, copies, copies), "Verified copies permit closing");
        Check(!MergePolicy.CopiesMatch(source, copies, new List<Tab> { copies[0] }), "Closed destination tab prevents closing");
        Check(!MergePolicy.CopiesMatch(source, copies, new List<Tab> { copies[0], T(2, 21, "C") }), "Navigated destination tab prevents closing");
        Check(!MergePolicy.CopiesMatch(source, new List<Tab> { copies[0], copies[0] }, copies), "One destination cannot stand in for two tabs");
        Check(!MergePolicy.SameTabs(source, new List<Tab> { T(3, 10, "A"), T(1, 11, "B") }), "Moved source tab prevents closing");
    }
    static IntPtr Open(string path, Merger merger)
    {
        var before = Native.Windows();
        Process.Start("explorer.exe", "/n,\"" + path + "\"");
        var timer = Stopwatch.StartNew();
        while (timer.ElapsedMilliseconds < 12000)
        {
            var added = Native.Windows().Except(before).ToList();
            if (added.Count > 0)
            {
                var tab = merger.Snapshot(added, false).FirstOrDefault(t => t.Path == path && Native.Tabs(t.Window).Count == 1);
                if (tab != null) return tab.Window;
            }
            Merger.Pause();
        }
        throw new Exception("Test Explorer window did not open.");
    }
    static void Integration()
    {
        string root = Path.Combine(Path.GetTempPath(), "ExplorerMerge-Test-" + Guid.NewGuid().ToString("N"));
        var paths = new[] { Path.Combine(root, "A"), Path.Combine(root, "B"), Path.Combine(root, "日本語 # 100% & space"), Path.Combine(root, "A") };
        foreach (string path in paths) Directory.CreateDirectory(path);
        var opened = new List<IntPtr>();
        try
        {
            using (var merger = new Merger())
            {
                foreach (string path in paths) opened.Add(Open(path, merger));
                Native.ShowWindow(opened[1], 3);
                var first = new List<IntPtr> { opened[1], opened[2] };
                var elapsed = Stopwatch.StartNew();
                merger.Merge(first);
                Console.WriteLine("TIMING: 1 tab merge = " + elapsed.ElapsedMilliseconds + " ms");
                Native.Rect area, frame;
                Native.GetPrimaryWorkArea(0x30, 0, out area, 0);
                Native.GetWindowRect(opened[1], out frame);
                Check(!Native.IsZoomed(opened[1]) && !Native.IsIconic(opened[1]) &&
                    Math.Abs(frame.Left + frame.Right - area.Left - area.Right) <= 2 &&
                    Math.Abs(frame.Top + frame.Bottom - area.Top - area.Bottom) <= 2, "Maximized destination becomes centered normal window");
                Check(merger.Errors.Count == 0, "First merge has no errors: " + String.Join("; ", merger.Errors));
                Check(!Native.IsWindow(opened[2]), "Verified source window closes");
                Check(merger.Snapshot(new[] { opened[1] }).Count == 2, "First destination has both tabs");
                elapsed.Restart();
                merger.Merge(new List<IntPtr> { opened[0], opened[1], opened[3] }, true);
                Console.WriteLine("TIMING: 2 additional tabs = " + elapsed.ElapsedMilliseconds + " ms");
                Check(merger.Errors.Count == 0, "Multi-tab merge has no errors: " + String.Join("; ", merger.Errors));
                var actual = merger.Snapshot(new[] { opened[1] }).Select(t => t.Path).OrderBy(p => p).ToArray();
                Check(actual.SequenceEqual(paths.OrderBy(p => p)), "All paths preserved, including Unicode, #, %, spaces and duplicates");
                Check(!Native.IsWindow(opened[0]) && !Native.IsWindow(opened[3]) && merger.ClosedWindows == 3 &&
                    merger.CopiedTabs == 3, "Kept the largest window and closed both verified sources");
                merger.Merge(new List<IntPtr> { opened[1] });
                Check(merger.Snapshot(new[] { opened[1] }).Count == 4, "Single-window invocation does nothing");
                Check(!Native.IsIconic(opened[1]), "Destination restored after successful merge");
            }
        }
        finally
        {
            // Only windows created by this test are closed. Folders are intentionally
            // left in TEMP, so the test contains no recursive deletion operation.
            CloseTestWindows(opened, paths);
        }
    }
    static void FailureRestoration()
    {
#if TESTING
        string root = Path.Combine(Path.GetTempPath(), "ExplorerMerge-Test-" + Guid.NewGuid().ToString("N"));
        var paths = new[] { Path.Combine(root, "Keep-A"), Path.Combine(root, "Keep-B") };
        foreach (var path in paths) Directory.CreateDirectory(path);
        var opened = new List<IntPtr>();
        try
        {
            using (var merger = new Merger())
            {
                foreach (var path in paths) opened.Add(Open(path, merger));
                Native.ShowWindow(opened[0], 3);
                var original = merger.Snapshot(new[] { opened[1] });
                merger.BeforeCopyVerificationForTest = delegate { throw new InvalidOperationException("Injected verification failure"); };
                merger.Merge(opened, true);
                Check(merger.Errors.Count == 1 && merger.ClosedWindows == 0, "Verification failure closes no source windows");
                Check(MergePolicy.SameTabs(original, merger.Snapshot(new[] { opened[1] })), "Failure preserves original source tab and location");
                Check(!Native.IsIconic(opened[0]) && Native.IsZoomed(opened[0]), "Failure restores maximized destination");
            }
        }
        finally { CloseTestWindows(opened, paths); }
#endif
    }
    static void PartialCloseFailure()
    {
        string root = Path.Combine(Path.GetTempPath(), "ExplorerMerge-Test-" + Guid.NewGuid().ToString("N"));
        var paths = new[] { "Destination", "Verified", "Keep" }.Select(p => Path.Combine(root, p)).ToArray();
        foreach (var path in paths) Directory.CreateDirectory(path);
        var opened = new List<IntPtr>();
        try
        {
            using (var merger = new Merger())
            {
                foreach (var path in paths) opened.Add(Open(path, merger));
                merger.BeforeCloseCheckForTest = posted => {
                    if (posted == 1) throw new InvalidOperationException("Stop after first close request");
                };
                merger.Merge(opened, true);
                Check(merger.Errors.Count == 1 && merger.ClosedWindows == 1 && merger.SkippedWindows == 1,
                    "Partial failure accounts for the outstanding request");
                Check(!Native.IsWindow(opened[1]) && Native.IsWindow(opened[2]) && !Native.IsIconic(opened[0]),
                    "Pending close finishes and unverified source stays open");
            }
        }
        finally { CloseTestWindows(opened, paths); }
    }
    static void Benchmark()
    {
        string root = Path.Combine(Path.GetTempPath(), "ExplorerMerge-Test-" + Guid.NewGuid().ToString("N"));
        var paths = Enumerable.Range(0, 6).Select(i => Path.Combine(root, "Folder-" + i)).ToArray();
        foreach (string path in paths)
        {
            Directory.CreateDirectory(path);
            for (int i = 0; i < 100; i++) File.WriteAllText(Path.Combine(path, "File-" + i + ".txt"), "test");
        }
        var opened = new List<IntPtr>();
        try
        {
            using (var merger = new Merger())
            {
                foreach (string path in paths) opened.Add(Open(path, merger));
                var elapsed = Stopwatch.StartNew();
                int readsBefore = merger.FolderReads;
                merger.Merge(opened, true);
                long ms = elapsed.ElapsedMilliseconds;
                int reads = merger.FolderReads - readsBefore;
                Check(merger.Errors.Count == 0, "Benchmark completed: " + String.Join("; ", merger.Errors));
                var actual = merger.Snapshot().Where(t => t.Window == opened[0]).Select(t => t.Path).OrderBy(p => p);
                Check(actual.SequenceEqual(paths.OrderBy(p => p)), "Benchmark preserved all six folders");
                Check(opened.Skip(1).All(w => !Native.IsWindow(w)), "Benchmark closed only verified sources");
                Console.WriteLine("BENCHMARK: 6 windows -> 1, 5 tabs copied, 100 files/folder: " + ms + " ms");
                Console.WriteLine("Folder-location reads during merge: " + reads);
            }
        }
        finally
        {
            CloseTestWindows(opened, paths);
        }
    }
    [STAThread]
    static int Main(string[] args)
    {
        try
        {
            PolicyTests();
            if (args.Contains("--cleanup-test-windows"))
            {
                using (var merger = new Merger())
                    foreach (var group in merger.Snapshot().GroupBy(t => t.Window))
                        if (group.Count() == Native.Tabs(group.Key).Count && group.All(t => t.Path.StartsWith(
                            Path.Combine(Path.GetTempPath(), "ExplorerMerge-Test-"), StringComparison.OrdinalIgnoreCase)))
                            Native.PostMessage(group.Key, 0x112, new IntPtr(0xF060), IntPtr.Zero);
            }
            if (args.Contains("--integration")) { Integration(); FailureRestoration(); PartialCloseFailure(); }
            if (args.Contains("--benchmark")) Benchmark();
            Console.WriteLine(checks + " checks passed.");
            return 0;
        }
        catch (Exception e) { Console.Error.WriteLine(e); return 1; }
    }
}
