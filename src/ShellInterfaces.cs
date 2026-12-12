using System.Runtime.InteropServices;

namespace ExplorerMerge
{
    // Dispatch IDs from the Windows Shell and Microsoft Internet Controls
    // type libraries. Only the members needed by Explorer Merge are declared.
    [ComImport, Guid("D8F015C0-C278-11CE-A49E-444553540000"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    interface IShellDispatch
    {
        [DispId(1610743812)] object Windows();
    }

    [ComImport, Guid("85CB6900-4D95-11CF-960C-0080C7F4EE85"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    interface IShellWindows
    {
        [DispId(1610743808)] int Count { get; }
        [DispId(0)] object Item(object index);
    }

    [ComImport, Guid("D30C1661-CDAF-11D0-8A3E-00C04FC9E26E"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    interface IWebBrowser2
    {
        [DispId(212)] bool Busy { get; }
        [DispId(203)] object Document { get; }
        [DispId(500)] void Navigate2(object target);
    }

    [ComImport, Guid("E7A1AF80-4D96-11CF-960C-0080C7F4EE85"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    interface IShellFolderViewDual
    {
        [DispId(1610743810)] object Folder { get; }
    }

    [ComImport, Guid("F0D2D8EF-3890-11D2-BF8B-00C04FB93661"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    interface IFolder2
    {
        [DispId(1610809344)] object Self { get; }
    }

    [ComImport, Guid("FAC32C80-CBE4-11CE-8350-444553540000"), InterfaceType(ComInterfaceType.InterfaceIsIDispatch)]
    interface IFolderItem
    {
        [DispId(1610743812)] string Path { get; }
    }
}
