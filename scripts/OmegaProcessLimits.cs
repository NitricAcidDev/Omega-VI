using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;

public static class OmegaProcessLimits
{
    private const uint CreateSuspended = 0x00000004;
    private const uint CreateNoWindow = 0x08000000;
    private const uint UseStandardHandles = 0x00000100;
    private const uint JobMemory = 0x00000200;
    private const uint CpuEnableHardCap = 0x00000005;
    private const int ExtendedLimits = 9;
    private const int CpuRateControl = 15;

    public static int Run(string executable, string[] arguments, string directory, int cpuPercent, int ramGiB)
    {
        IntPtr job = CreateJobObject(IntPtr.Zero, IntPtr.Zero);
        if (job == IntPtr.Zero) throw Error("Could not create the game resource limits");
        try
        {
            if (cpuPercent != 0)
            {
                var cpu = new CpuRate { Flags = CpuEnableHardCap, Rate = (uint)cpuPercent * 100 };
                if (!SetInformationJobObject(job, CpuRateControl, ref cpu, (uint)Marshal.SizeOf(typeof(CpuRate))))
                    throw Error("Windows could not set the CPU limit");
            }
            if (ramGiB != 0)
            {
                var memory = new ExtendedLimit();
                memory.Basic.Flags = JobMemory;
                memory.JobMemoryLimit = new UIntPtr((ulong)ramGiB * 1024 * 1024 * 1024);
                if (!SetInformationJobObject(job, ExtendedLimits, ref memory, (uint)Marshal.SizeOf(typeof(ExtendedLimit))))
                    throw Error("Windows could not set the RAM commit limit");
            }

            var command = new StringBuilder(Quote(executable));
            foreach (string argument in arguments) command.Append(' ').Append(Quote(argument));
            var startup = new StartupInfo
            {
                Size = (uint)Marshal.SizeOf(typeof(StartupInfo)),
                Flags = UseStandardHandles,
                Input = GetStdHandle(-10),
                Output = GetStdHandle(-11),
                Error = GetStdHandle(-12)
            };

            ProcessInfo child;
            uint flags = CreateSuspended | (GetConsoleWindow() == IntPtr.Zero ? CreateNoWindow : 0);
            if (!CreateProcess(executable, command, IntPtr.Zero, IntPtr.Zero, true, flags,
                IntPtr.Zero, directory, ref startup, out child))
                throw Error("Could not start the game runner");

            bool started = false;
            try
            {
                if (!AssignProcessToJobObject(job, child.Process))
                    throw Error("Windows could not apply the CPU or RAM limit to the game runner");
                if (ResumeThread(child.Thread) == uint.MaxValue)
                    throw Error("Could not start the limited game runner");
                started = true;
                uint code;
                if (WaitForSingleObject(child.Process, uint.MaxValue) != 0 || !GetExitCodeProcess(child.Process, out code))
                    throw Error("Could not read the game runner exit status");
                return unchecked((int)code);
            }
            finally
            {
                if (!started) TerminateProcess(child.Process, 1);
                CloseHandle(child.Thread);
                CloseHandle(child.Process);
            }
        }
        finally
        {
            // Without kill-on-close, the job remains associated with its processes until they exit.
            CloseHandle(job);
        }
    }

    private static string Quote(string value)
    {
        // Windows treats backslashes preceding a quote differently from other backslashes.
        var quoted = new StringBuilder("\"");
        int slashes = 0;
        foreach (char character in value)
        {
            if (character == '\\')
            {
                slashes++;
                continue;
            }
            if (character == '"') quoted.Append('\\', slashes + 1);
            quoted.Append('\\', slashes).Append(character);
            slashes = 0;
        }
        return quoted.Append('\\', 2 * slashes).Append('"').ToString();
    }

    private static Win32Exception Error(string action)
    {
        int code = Marshal.GetLastWin32Error();
        return new Win32Exception(code, action + ". " + new Win32Exception(code).Message);
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct CpuRate
    {
        public uint Flags, Rate;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct BasicLimit
    {
        public long ProcessTime, JobTime;
        public uint Flags;
        public UIntPtr MinWorkingSet, MaxWorkingSet;
        public uint ActiveProcessLimit;
        public UIntPtr Affinity;
        public uint Priority, SchedulingClass;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ExtendedLimit
    {
        public BasicLimit Basic;
        public ulong Reads, Writes, OtherOperations, ReadBytes, WrittenBytes, OtherBytes;
        public UIntPtr ProcessMemoryLimit, JobMemoryLimit, PeakProcessMemory, PeakJobMemory;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct StartupInfo
    {
        public uint Size;
        public IntPtr Reserved, Desktop, Title;
        public uint X, Y, Width, Height, Columns, Rows, Fill, Flags;
        public ushort Show, ReservedSize;
        public IntPtr ReservedBytes, Input, Output, Error;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct ProcessInfo
    {
        public IntPtr Process, Thread;
        public uint ProcessId, ThreadId;
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateJobObject(IntPtr attributes, IntPtr name);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool SetInformationJobObject(IntPtr job, int infoClass, ref CpuRate value, uint bytes);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool SetInformationJobObject(IntPtr job, int infoClass, ref ExtendedLimit value, uint bytes);

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern bool CreateProcess(string file, StringBuilder command, IntPtr processAttributes, IntPtr threadAttributes,
        bool inheritHandles, uint flags, IntPtr environment, string directory, ref StartupInfo startup, out ProcessInfo child);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern uint ResumeThread(IntPtr thread);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern uint WaitForSingleObject(IntPtr handle, uint milliseconds);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool GetExitCodeProcess(IntPtr process, out uint code);

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetStdHandle(int descriptor);

    [DllImport("kernel32.dll")]
    private static extern IntPtr GetConsoleWindow();

    [DllImport("kernel32.dll")]
    private static extern bool TerminateProcess(IntPtr process, uint code);

    [DllImport("kernel32.dll")]
    private static extern bool CloseHandle(IntPtr handle);
}
