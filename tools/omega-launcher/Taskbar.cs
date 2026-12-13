using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;

namespace OmegaLauncher;

/// One taskbar button for the launcher and its update window. The update
/// window runs from a copy of the exe in %TEMP% (the update replaces the
/// launcher's own), so Windows would group it apart by path; both processes
/// claim the same AppUserModelID instead. A shortcut pinned without that ID
/// would then stand apart from the running launcher, so the shortcuts that
/// start this launcher (beside the checkout, and the taskbar's pinned copy)
/// get the same ID written into them.
internal static class Taskbar
{
    internal const string AppId = "OmegaVI.Launcher";

    [DllImport("shell32.dll", CharSet = CharSet.Unicode)]
    private static extern int SetCurrentProcessExplicitAppUserModelID(string appId);

    /// Before any window is made.
    internal static void ClaimAppId()
    {
        try { _ = SetCurrentProcessExplicitAppUserModelID(Launcher.PreviewMode ? AppId : AppId + ".Legacy"); }
        catch (Exception e) when (e is EntryPointNotFoundException or DllNotFoundException) { }
    }

    /// Writes the ID into the shortcuts in these folders, and the pinned taskbar
    /// ones, that start `exe`; shortcuts that already have it are left alone.
    internal static void TagShortcuts(string exe, IEnumerable<string?> folders)
    {
        try
        {
            string pinned = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
                "Microsoft", "Internet Explorer", "Quick Launch", "User Pinned", "TaskBar");
            var files = new List<string>();
            foreach (string? folder in folders.Append(pinned))
            {
                if (folder is null || !Directory.Exists(folder)) continue;
                files.AddRange(Directory.EnumerateFiles(folder, "*.lnk"));
            }
            string target = Path.GetFullPath(exe);
            foreach (string file in files.Distinct(StringComparer.OrdinalIgnoreCase))
                Tag(file, target);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or COMException) { }
    }

    private static void Tag(string file, string target)
    {
        object? link = null;
        try
        {
            link = Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("00021401-0000-0000-C000-000000000046"))!);
            if (link is not IShellLinkW shell || link is not IPersistFile persist || link is not IPropertyStore store) return;
            persist.Load(file, 2); // STGM_READWRITE
            var path = new char[1024];
            shell.GetPath(path, path.Length, IntPtr.Zero, 0);
            string linked = new string(path).TrimEnd('\0');
            if (linked.Length == 0 || !string.Equals(Path.GetFullPath(linked), target, StringComparison.OrdinalIgnoreCase)) return;
            var key = new PropertyKey { Format = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), Id = 5 };
            var value = new PropVariant();
            store.GetValue(ref key, ref value);
            string? current = value.Type == 31 ? Marshal.PtrToStringUni(value.Pointer) : null;
            _ = PropVariantClear(ref value);
            if (current == AppId) return;
            var id = new PropVariant { Type = 31, Pointer = Marshal.StringToCoTaskMemUni(AppId) };
            try
            {
                store.SetValue(ref key, ref id);
                store.Commit();
                persist.Save(null, true);
            }
            finally { _ = PropVariantClear(ref id); }
        }
        catch (Exception e) when (e is COMException or UnauthorizedAccessException or IOException or ArgumentException or InvalidCastException) { }
        finally
        {
            if (link is not null && Marshal.IsComObject(link)) Marshal.FinalReleaseComObject(link);
        }
    }

    [DllImport("ole32.dll")]
    private static extern int PropVariantClear(ref PropVariant value);

    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    private struct PropertyKey
    {
        public Guid Format;
        public uint Id;
    }

    [StructLayout(LayoutKind.Explicit, Size = 24)]
    private struct PropVariant
    {
        [FieldOffset(0)] public ushort Type;
        [FieldOffset(8)] public IntPtr Pointer;
    }

    [ComImport, Guid("000214F9-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IShellLinkW
    {
        void GetPath([Out, MarshalAs(UnmanagedType.LPArray, SizeParamIndex = 1)] char[] file, int size, IntPtr findData, uint flags);
        // The rest of IShellLinkW is not called, so it is not declared.
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    private interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, ref PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }
}
