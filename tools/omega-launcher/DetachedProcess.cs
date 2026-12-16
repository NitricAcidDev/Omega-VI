using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text;
using Microsoft.Win32.SafeHandles;

/// <summary>
/// Starts the game as a child of Explorer, not of the launcher, with its output going straight to
/// the log files. PresentMon rolls a process's frames into the process that started it, so a game
/// started by the launcher was listed under the launcher's name and never on its own.
/// </summary>
internal static class DetachedProcess
{
    private const uint ProcessCreateProcess = 0x0080, ProcessDupHandle = 0x0040;
    private const uint ExtendedStartupInfoPresent = 0x00080000, CreateUnicodeEnvironment = 0x00000400, CreateNoWindowFlag = 0x08000000;
    private const uint DuplicateCloseSource = 1, DuplicateSameAccess = 2;
    private const int ParentProcessAttribute = 0x00020000, StartfUseStdHandles = 0x100;

    /// <summary>A game started by Explorer: the process to watch, and its exit code (which a process
    /// not started by this one cannot give through <see cref="Process"/>).</summary>
    internal sealed class Run(Process process, IntPtr handle) : IDisposable
    {
        internal Process Process { get; } = process;

        internal int ExitCode => GetExitCodeProcess(handle, out int code) ? code : 0;

        public void Dispose()
        {
            Process.Dispose();
            CloseHandle(handle);
        }
    }

    /// <summary>The started game, or null if it could not be started this way.</summary>
    internal static Run? Start(ProcessStartInfo start, SafeFileHandle stdout, SafeFileHandle stderr)
    {
        IntPtr parent = IntPtr.Zero, attributes = IntPtr.Zero, parentSlot = IntPtr.Zero;
        var duplicated = new List<IntPtr>();
        try
        {
            using var explorer = FindExplorer();
            if (explorer is null) return null;
            parent = OpenProcess(ProcessCreateProcess | ProcessDupHandle, false, explorer.Id);
            if (parent == IntPtr.Zero) return null;
            IntPtr output = Duplicate(stdout, parent, duplicated), error = Duplicate(stderr, parent, duplicated);
            if (output == IntPtr.Zero || error == IntPtr.Zero) return null;

            IntPtr size = IntPtr.Zero;
            InitializeProcThreadAttributeList(IntPtr.Zero, 1, 0, ref size);
            attributes = Marshal.AllocHGlobal(size);
            if (!InitializeProcThreadAttributeList(attributes, 1, 0, ref size)) return null;
            parentSlot = Marshal.AllocHGlobal(IntPtr.Size);
            Marshal.WriteIntPtr(parentSlot, parent);
            if (!UpdateProcThreadAttribute(attributes, 0, (IntPtr)ParentProcessAttribute, parentSlot, (IntPtr)IntPtr.Size,
                    IntPtr.Zero, IntPtr.Zero)) return null;

            var info = new StartupInfoEx
            {
                Info = new StartupInfo
                {
                    cb = Marshal.SizeOf<StartupInfoEx>(), dwFlags = StartfUseStdHandles,
                    hStdOutput = output, hStdError = error,
                },
                AttributeList = attributes,
            };
            var line = new StringBuilder(Quote(start.FileName));
            foreach (string argument in start.ArgumentList) line.Append(' ').Append(Quote(argument));
            string block = EnvironmentBlock(start);
            if (!CreateProcessW(null, line, IntPtr.Zero, IntPtr.Zero, true,
                    ExtendedStartupInfoPresent | CreateUnicodeEnvironment | CreateNoWindowFlag, block,
                    start.WorkingDirectory.Length > 0 ? start.WorkingDirectory : null, ref info, out var created))
                return null;
            CloseHandle(created.hThread);
            try { return new Run(Process.GetProcessById(created.dwProcessId), created.hProcess); }
            catch (ArgumentException)
            {
                CloseHandle(created.hProcess);
                return null;
            }
        }
        catch (Exception e) when (e is Win32Exception or IOException or UnauthorizedAccessException or InvalidOperationException)
        {
            return null;
        }
        finally
        {
            // The handles lent to Explorer are closed there; the game keeps its own copies.
            foreach (IntPtr handle in duplicated)
                DuplicateHandle(parent, handle, IntPtr.Zero, out _, 0, false, DuplicateCloseSource);
            if (attributes != IntPtr.Zero) { DeleteProcThreadAttributeList(attributes); Marshal.FreeHGlobal(attributes); }
            if (parentSlot != IntPtr.Zero) Marshal.FreeHGlobal(parentSlot);
            if (parent != IntPtr.Zero) CloseHandle(parent);
        }
    }

    private static Process? FindExplorer()
    {
        int session = Process.GetCurrentProcess().SessionId;
        Process? found = null;
        foreach (var process in Process.GetProcessesByName("explorer"))
        {
            if (found is null && process.SessionId == session) found = process; else process.Dispose();
        }
        return found;
    }

    private static IntPtr Duplicate(SafeFileHandle handle, IntPtr parent, List<IntPtr> duplicated)
    {
        if (!DuplicateHandle(GetCurrentProcess(), handle.DangerousGetHandle(), parent, out IntPtr copy, 0, true, DuplicateSameAccess))
            return IntPtr.Zero;
        duplicated.Add(copy);
        return copy;
    }

    private static string EnvironmentBlock(ProcessStartInfo start)
    {
        var lines = new List<string>();
        foreach (var pair in start.Environment)
            if (pair.Value is not null) lines.Add(pair.Key + "=" + pair.Value);
        lines.Sort(StringComparer.OrdinalIgnoreCase);
        return string.Join('\0', lines) + "\0\0";
    }

    private static string Quote(string argument)
    {
        if (argument.Length > 0 && argument.IndexOfAny([' ', '\t', '"']) < 0) return argument;
        var text = new StringBuilder("\"");
        int slashes = 0;
        foreach (char c in argument)
        {
            if (c == '\\') { slashes++; continue; }
            if (c == '"') text.Append('\\', slashes * 2 + 1).Append('"');
            else text.Append('\\', slashes).Append(c);
            slashes = 0;
        }
        return text.Append('\\', slashes * 2).Append('"').ToString();
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct StartupInfo
    {
        public int cb;
        public string? lpReserved, lpDesktop, lpTitle;
        public int dwX, dwY, dwXSize, dwYSize, dwXCountChars, dwYCountChars, dwFillAttribute, dwFlags;
        public short wShowWindow, cbReserved2;
        public IntPtr lpReserved2, hStdInput, hStdOutput, hStdError;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct StartupInfoEx
    {
        public StartupInfo Info;
        public IntPtr AttributeList;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessInformation
    {
        public IntPtr hProcess, hThread;
        public int dwProcessId, dwThreadId;
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern IntPtr OpenProcess(uint access, bool inherit, int pid);

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetCurrentProcess();

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GetExitCodeProcess(IntPtr handle, out int code);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool CloseHandle(IntPtr handle);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DuplicateHandle(IntPtr sourceProcess, IntPtr source, IntPtr targetProcess, out IntPtr target,
        uint access, bool inherit, uint options);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool InitializeProcThreadAttributeList(IntPtr list, int count, int flags, ref IntPtr size);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool UpdateProcThreadAttribute(IntPtr list, uint flags, IntPtr attribute, IntPtr value, IntPtr size,
        IntPtr previous, IntPtr returned);

    [DllImport("kernel32.dll")]
    private static extern void DeleteProcThreadAttributeList(IntPtr list);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcessW(string? application, StringBuilder commandLine, IntPtr processAttributes,
        IntPtr threadAttributes, bool inheritHandles, uint flags, [MarshalAs(UnmanagedType.LPWStr)] string environment,
        string? directory, ref StartupInfoEx info, out ProcessInformation created);
}
