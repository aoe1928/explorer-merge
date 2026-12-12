using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

namespace ExplorerMerge
{
    sealed class Tab
    {
        internal IntPtr Window, Handle;
        internal string Path;
        internal byte[] Pidl;
    }
    // Conservative gates: a source window is closed only when every original tab
    // still exists unchanged, and every corresponding destination tab is verified.
    static class MergePolicy
    {
        internal static IntPtr Destination(IList<IntPtr> eligible, ILookup<IntPtr, Tab> groups, bool preferMostTabs)
        {
            // OrderByDescending is stable, so ties keep the frontmost eligible window.
            return preferMostTabs ? eligible.OrderByDescending(w => groups[w].Count()).First() : eligible[0];
        }
        internal static bool SameTabs(IList<Tab> expected, IList<Tab> actual)
        {
            return expected.Count > 0 && expected.Count == actual.Count &&
                expected.All(a => actual.Count(b => a.Handle == b.Handle && a.Window == b.Window &&
                    String.Equals(a.Path, b.Path, StringComparison.Ordinal)) == 1);
        }
        internal static bool CopiesMatch(IList<Tab> source, IList<Tab> copies, IList<Tab> current)
        {
            return source.Count > 0 && source.Count == copies.Count &&
                copies.Select(t => t.Handle).Distinct().Count() == copies.Count &&
                source.Select((s, i) => String.Equals(s.Path, copies[i].Path, StringComparison.Ordinal)).All(b => b) &&
                copies.All(c => current.Any(t => t.Window == c.Window && t.Handle == c.Handle &&
                    String.Equals(t.Path, c.Path, StringComparison.Ordinal)));
        }
    }
    sealed class Merger : IDisposable
    {
        readonly object shell;
        readonly IShellWindows windows;
        readonly Dictionary<IntPtr, object> browsers = new Dictionary<IntPtr, object>();
        internal int FolderReads;
#if TESTING
        internal Action BeforeCopyVerificationForTest;
        internal Action<int> BeforeCloseCheckForTest;
#endif
        internal int ClosedWindows, CopiedTabs, SkippedWindows;
        internal readonly List<string> Errors = new List<string>();
        internal Merger()
        {
            shell = Activator.CreateInstance(Type.GetTypeFromProgID("Shell.Application", true));
            windows = (IShellWindows)((IShellDispatch)shell).Windows();
        }
        static void Release(object value)
        {
            if (value != null && Marshal.IsComObject(value)) Marshal.ReleaseComObject(value);
        }
        internal static IntPtr TabHandle(object browser)
        {
            var sp = (IServiceProvider)browser;
            var guid = new Guid("000214E2-0000-0000-C000-000000000046");
            IShellBrowser sb = null;
            try
            {
                Marshal.ThrowExceptionForHR(sp.QueryService(ref guid, ref guid, out sb));
                IntPtr hwnd;
                Marshal.ThrowExceptionForHR(sb.GetWindow(out hwnd));
                return hwnd;
            }
            finally { Release(sb); }
        }
        Tab Read(object browser, IntPtr handle, bool includePidl)
        {
            if (Native.ClassName(handle) != "ShellTabWindowClass") return null;
            object document = null, folder = null, item = null;
            try
            {
                var web = (IWebBrowser2)browser;
                if (web.Busy) return null;
                FolderReads++;
                document = web.Document;
                if (document == null) return null;
                folder = ((IShellFolderViewDual)document).Folder;
                if (folder == null) return null;
                item = ((IFolder2)folder).Self;
                if (item == null) return null;
                string path = ((IFolderItem)item).Path;
                if (String.IsNullOrEmpty(path)) return null;
                return new Tab { Handle = handle, Window = Native.GetAncestor(handle, 2), Path = path,
                    Pidl = includePidl ? Native.ItemIdList(item) : null };
            }
            finally { Release(item); Release(folder); Release(document); }
        }
        internal List<Tab> Snapshot(IEnumerable<IntPtr> onlyWindows = null, bool includePidl = true)
        {
            var result = new List<Tab>();
            var selected = onlyWindows == null ? null : new HashSet<IntPtr>(onlyWindows);
            int count = windows.Count;
            for (int i = 0; i < count; i++)
            {
                object browser = null;
                try
                {
                    browser = windows.Item(i);
                    if (browser == null) continue;
                    IntPtr handle = TabHandle(browser);
                    if (selected != null && !selected.Contains(Native.GetAncestor(handle, 2))) continue;
                    Tab tab = Read(browser, handle, includePidl);
                    if (tab != null && !result.Any(t => t.Handle == tab.Handle)) result.Add(tab);
                    if (tab != null)
                    {
                        object previous;
                        if (browsers.TryGetValue(handle, out previous)) Release(previous);
                        browsers[handle] = browser;
                        browser = null; // Cache owns this COM reference until Dispose.
                    }
                }
                catch (COMException) { }
                catch (InvalidCastException) { }
                finally { Release(browser); }
            }
            return result;
        }
        object FindBrowser(IntPtr handle, int count)
        {
            object cached;
            if (browsers.TryGetValue(handle, out cached)) return cached;
            // New ShellWindows entries normally appear at the end. Do not read
            // unrelated folder contents merely to locate a new tab's COM object.
            for (int i = count - 1; i >= 0; i--)
            {
                object browser = null;
                bool matched = false;
                try
                {
                    browser = windows.Item(i);
                    if (browser == null) continue;
                    try { matched = TabHandle(browser) == handle; }
                    catch (COMException) { }
                    catch (InvalidCastException) { }
                    if (matched)
                    {
                        browsers.Add(handle, browser);
                        cached = browser;
                        browser = null;
                        return cached;
                    }
                }
                finally { Release(browser); }
            }
            return null;
        }
        Tab ReadKnown(IntPtr handle, bool includePidl)
        {
            object browser;
            if (!Native.IsWindow(handle) || !browsers.TryGetValue(handle, out browser)) return null;
            try { return Read(browser, handle, includePidl); }
            catch (COMException) { return null; }
            catch (InvalidCastException) { return null; }
        }
        List<Tab> ReadKnown(IEnumerable<Tab> tabs)
        {
            return tabs.Select(t => ReadKnown(t.Handle, false)).Where(t => t != null).ToList();
        }
        internal static void Pause()
        {
            Application.DoEvents();
            Thread.Sleep(25);
        }
        static bool Complete(IntPtr window, IList<Tab> tabs)
        {
            var handles = Native.Tabs(window);
            return tabs.Count > 0 && handles.Count == tabs.Count &&
                handles.All(h => tabs.Count(t => t.Handle == h && t.Window == window) == 1);
        }
        sealed class PendingCopy
        {
            internal Tab Source;
            internal IntPtr Handle, Destination;
            internal Tab Verified;
        }
        PendingCopy BeginCopy(Tab source, IntPtr destination, HashSet<IntPtr> expected)
        {
            int entries = windows.Count;
            var before = Native.Tabs(destination);
            if (before.Count == 0 || !expected.SetEquals(before))
                throw new InvalidOperationException("Destination tabs changed.");
            // Explorer has no documented create-tab API. Never inject global keys.
            if (!Native.PostMessage(before[0], 0x111, new IntPtr(0xA21B), IntPtr.Zero))
                throw new InvalidOperationException("Explorer rejected the new-tab request.");
            var timer = Stopwatch.StartNew();
            IntPtr added = IntPtr.Zero;
            object browser = null;
            while (timer.ElapsedMilliseconds < 8000)
            {
                var current = Native.Tabs(destination);
                var newHandles = current.Except(before).ToList();
                if (newHandles.Count > 1 || current.Count != before.Count + newHandles.Count ||
                    (added != IntPtr.Zero && !newHandles.Contains(added)))
                    throw new InvalidOperationException("Tabs changed during merging. Please retry without interacting with Explorer.");
                if (newHandles.Count == 1)
                {
                    added = newHandles[0];
                    // Registration lags behind HWND creation. A simultaneous close
                    // can mask growth, so fall back to matching handles after a delay.
                    int count = windows.Count;
                    if (count > entries || timer.ElapsedMilliseconds >= 800)
                        browser = FindBrowser(added, count);
                    if (browser != null) break;
                }
                Pause();
            }
            if (added == IntPtr.Zero || browser == null)
                throw new TimeoutException("Explorer did not register the new tab.");
            // A PIDL is passed as a SAFEARRAY of bytes, avoiding URL interpretation
            // of #, %, Unicode, UNC paths and shell namespace folders.
            if (!expected.Add(added) || !expected.SetEquals(Native.Tabs(destination)))
                throw new InvalidOperationException("Destination tabs changed before navigation.");
            ((IWebBrowser2)browser).Navigate2(source.Pidl);
            return new PendingCopy { Source = source, Handle = added, Destination = destination };
        }
        void WaitForCopies(List<PendingCopy> pending)
        {
            var timer = Stopwatch.StartNew();
            while (timer.ElapsedMilliseconds < 12000)
            {
                foreach (var copy in pending.Where(p => p.Verified == null))
                {
                    var tab = ReadKnown(copy.Handle, false);
                    if (tab != null && tab.Window == copy.Destination && tab.Path == copy.Source.Path)
                    {
                        copy.Verified = tab;
                        CopiedTabs++;
                    }
                }
                if (pending.All(p => p.Verified != null)) return;
                Pause();
            }
            // Leave both original and destination open on any uncertain outcome.
            throw new TimeoutException("The new tab could not be verified. Original window was kept open.");
        }
        internal void Merge(List<IntPtr> requested, bool preferMostTabs = false)
        {
            var visible = Native.Windows();
            if (requested != null) visible = requested.Where(h => visible.Contains(h)).Distinct().ToList();
            if (visible.Count < 2) return;
            var initial = Snapshot(visible);
            var groups = initial.ToLookup(t => t.Window);
            var eligible = visible.Where(w => Complete(w, groups[w].ToList())).ToList();
            SkippedWindows += visible.Count - eligible.Count;
            if (eligible.Count < 2) return;
            IntPtr destination = MergePolicy.Destination(eligible, groups, preferMostTabs);
            var expected = new HashSet<IntPtr>(groups[destination].Select(t => t.Handle));
            var sources = eligible.Where(w => w != destination).ToList();
            var closing = new List<IntPtr>();
            bool wasMaximized = Native.IsZoomed(destination);
            // Minimize rather than disable redraw: a crash cannot leave the
            // Explorer frame invisible or permanently unable to repaint.
            if (!Native.IsIconic(destination)) Native.ShowWindow(destination, 7);
            try
            {
                var pending = new List<PendingCopy>();
                foreach (var sourceWindow in sources)
                {
                    var originals = groups[sourceWindow].ToList();
                    var now = ReadKnown(originals);
                    if (!Complete(sourceWindow, now) || !MergePolicy.SameTabs(originals, now))
                        throw new InvalidOperationException("Source tabs changed before merging.");
                    foreach (var original in originals) pending.Add(BeginCopy(original, destination, expected));
                }
                // Folder loads overlap. No source is closed until every requested
                // copy has reached its expected location.
#if TESTING
                if (BeforeCopyVerificationForTest != null) BeforeCopyVerificationForTest();
#endif
                WaitForCopies(pending);
                foreach (var sourceWindow in sources)
                {
#if TESTING
                    if (BeforeCloseCheckForTest != null) BeforeCloseCheckForTest(closing.Count);
#endif
                    var originals = groups[sourceWindow].ToList();
                    var copies = pending.Where(p => p.Source.Window == sourceWindow).Select(p => p.Verified).ToList();
                    var current = ReadKnown(originals.Concat(copies));
                    var sourceNow = current.Where(t => t.Window == sourceWindow).ToList();
                    if (!Complete(sourceWindow, sourceNow) || !MergePolicy.SameTabs(originals, sourceNow) ||
                        !MergePolicy.CopiesMatch(originals, copies, current) ||
                        !expected.SetEquals(Native.Tabs(destination)))
                        throw new InvalidOperationException("Tabs changed during verification. Original window was kept open.");
                    // SC_CLOSE is the title-bar Close action. WM_CLOSE and the
                    // shell automation Quit method can close only the active tab.
                    if (!Native.PostMessage(sourceWindow, 0x112, new IntPtr(0xF060), IntPtr.Zero))
                        throw new InvalidOperationException("Explorer rejected the window-close request.");
                    closing.Add(sourceWindow);
                }
            }
            catch (Exception e)
            {
                Errors.Add(e is COMException ? "Explorer communication failed; remaining source windows kept." : e.Message);
            }
            finally
            {
                // Wait once for verified requests, including those already posted
                // if verification failed for a later source. Never resend a close.
                var timer = Stopwatch.StartNew();
                while (closing.Any(Native.IsWindow) && timer.ElapsedMilliseconds < 5000) Pause();
                int remaining = closing.Count(Native.IsWindow);
                ClosedWindows += closing.Count - remaining;
                SkippedWindows += sources.Count - closing.Count + remaining;
                if (remaining != 0) Errors.Add("Explorer kept a source window open.");
                if (Native.IsWindow(destination))
                {
                    if (Errors.Count != 0) Native.ShowWindow(destination, wasMaximized ? 3 : 9);
                    else if (!Native.CenterOnPrimary(destination)) Errors.Add("Could not center the merged Explorer window.");
                    Native.SetForegroundWindow(destination);
                }
            }
        }
        public void Dispose()
        {
            foreach (object browser in browsers.Values) Release(browser);
            browsers.Clear();
            Release(windows);
            Release(shell);
        }
    }
}
