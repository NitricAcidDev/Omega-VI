using System.Diagnostics;
using System.Globalization;
using System.Runtime.Intrinsics.X86;
using System.Text;
using Microsoft.Win32;

namespace OmegaLauncher;

/// The System check: this PC and the Omega install (Windows, CPU, memory, graphics
/// card and driver, runtimes, build tools, game files and the runner), each with a
/// detail line and the fix the page offers where there is one. The idea of a
/// prerequisites check with one-click fixes comes from the Leila launcher by
/// tshado (https://github.com/tshadofr/Leila); this is Omega's own code.
internal sealed partial class Launcher
{
    internal const string VcRedistUrl = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

    internal enum Level { Ok, Warning, Required }

    /// One line of the check. `Fix` names the action of the button, when there is one.
    internal sealed record Check(string Name, Level Level, string Detail, string? Fix = null, string? FixLabel = null);

    /// What the checks need from the launcher, read on the UI thread first.
    internal sealed record CheckInputs(string? GameDirectory, string? Repo, string CacheFolder,
        string StreamlineFolder, bool Trainer, bool Preview, string? PreviewRunner);

    // ---- The checks (on a worker thread: no window controls here) ----

    internal static List<Check> CollectChecks(CheckInputs inputs)
    {
        var checks = new List<Check>();

        // Windows
        int build = Environment.OSVersion.Version.Build;
        string windows = $"{(build >= 22000 ? "Windows 11" : "Windows 10")} {RegistryText(@"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "DisplayVersion")} (build {build})".Replace("  ", " ");
        checks.Add(new("Windows 10 2004 or newer, 64-bit", build >= 19041 && Environment.Is64BitOperatingSystem ? Level.Ok : Level.Required, windows));

        // CPU
        string cpu = RegistryText(@"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")?.Trim() ?? "Unknown processor";
        checks.Add(new("Processor with AVX2", Avx2.IsSupported ? Level.Ok : Level.Required,
            $"{cpu} · {Environment.ProcessorCount} threads" + (Avx2.IsSupported ? "" : " · no AVX2, which the runner needs")));

        // Memory
        long ramMb = GC.GetGCMemoryInfo().TotalAvailableMemoryBytes / (1024 * 1024);
        checks.Add(new("16 GB of RAM", ramMb >= 15000 ? Level.Ok : Level.Warning,
            $"{(ramMb + 512) / 1024} GB" + (ramMb >= 15000 ? "" : " · less than 16 GB: expect stutter and low-memory mode helps")));
        var (pageOk, pageDetail) = PageFile();
        checks.Add(new("Page file", pageOk ? Level.Ok : Level.Warning, pageDetail, pageOk ? null : "pagefile", "Open settings"));

        // Graphics card and driver
        var gpu = BestAdapter();
        if (gpu is null)
            checks.Add(new("Direct3D 12 graphics card", Level.Required, "No graphics card found", "driver", "Get driver"));
        else
        {
            var g = gpu.Value;
            double gib = g.MemoryMb / 1024.0;
            checks.Add(new("Direct3D 12 graphics card", g.MemoryMb >= 6000 ? Level.Ok : g.MemoryMb >= 3500 ? Level.Warning : Level.Required,
                $"{g.Name} · {gib:0.#} GB" + (g.MemoryMb >= 6000 ? "" : " · under 6 GB of graphics memory")));
            string version = g.Vendor == "NVIDIA" && NvidiaDriverVersion(g.DriverVersion) is { } nv ? nv : g.DriverVersion;
            var age = g.DriverDate is { } date ? DateTime.Now - date : (TimeSpan?)null;
            bool old = age is { TotalDays: > 240 };
            checks.Add(new("Graphics driver", old ? Level.Warning : Level.Ok,
                $"{g.Vendor} {version}" + (g.DriverDate is { } d ? $" from {d:d MMM yyyy}" : "") + (old ? " · over eight months old, update it" : ""),
                old ? "driver" : null, "Get driver"));
        }

        // Runtimes and tools
        string? vc = VcRuntime();
        checks.Add(new("Microsoft Visual C++ runtime (x64)", vc is not null ? Level.Ok : Level.Required,
            vc is not null ? $"Version {vc}" : "Not installed. The runner needs it to start.", vc is null ? "vcredist" : null, "Install"));
        string? sdk = DotnetSdk();
        checks.Add(new(".NET 10 SDK", sdk is not null ? Level.Ok : Level.Warning,
            sdk is not null ? $"Version {sdk} · builds the launcher on update" : "Not found. Updates cannot rebuild the launcher without it.",
            sdk is null ? "dotnet" : null, "Get .NET"));
        string? cargo = FindCargo(inputs.Repo);
        checks.Add(new("Rust toolchain (cargo)", cargo is not null ? Level.Ok : Level.Warning,
            cargo ?? "Not found. Updates cannot rebuild the runner without it.", cargo is null ? "rust" : null, "Get Rust"));
        string? git = OnPath("git.exe");
        checks.Add(new("Git", git is not null ? Level.Ok : Level.Warning,
            git ?? "Not found. Updates and Verify files need it.", git is null ? "git" : null, "Get Git"));

        // Game and runners
        checks.Add(inputs.GameDirectory is { } game
            ? new("Game files", Level.Ok, game)
            : new("Game files", Level.Required, $"Choose your own Xbox game folder with {GameExe} on Home.", "game", "Choose folder"));
        // Omega's runner (Build-Omega.ps1 builds and installs it).
        bool runner = inputs.Preview ? inputs.PreviewRunner is not null : RunnerInstalled;
        if (inputs.Preview)
        {
            string? slot = inputs.PreviewRunner is { } previewRunner ? Path.GetDirectoryName(previewRunner) : null;
            checks.Add(new("Omega VI preview runner", runner ? Level.Ok : Level.Required,
                slot ?? "Preview runner missing. Use System → Update to build it.",
                !runner && inputs.Repo is not null ? "repair" : null, "Repair"));
            if (slot is not null)
            {
                bool custom = inputs.StreamlineFolder.Length > 0;
                string slDir = custom ? inputs.StreamlineFolder : Path.Combine(slot, "streamline");
                bool sl = PreviewStreamlinePresent(slDir);
                checks.Add(new("NVIDIA Streamline", sl ? Level.Ok : Level.Required,
                    sl ? slDir : custom
                        ? "The selected Streamline folder is missing required DLLs. Change it under Settings → Folders."
                        : "Streamline files are missing from the preview runner. Use Verify files to repair.",
                    !sl && !custom && inputs.Repo is not null ? "repair" : null, "Repair"));
            }
        }
        else
        {
            checks.Add(new("Omega VI runner", runner ? Level.Ok : Level.Required,
                runner ? RunnerDir : inputs.Repo is null
                    ? "The launcher is not inside an Omega VI checkout" : "Not built. Run Build-Omega.ps1 or Verify files, Repair.",
                !runner && inputs.Repo is not null ? "repair" : null, "Repair"));
            if (runner)
            {
                string slDir = StreamlineDir(inputs.StreamlineFolder);
                bool sl = File.Exists(Path.Combine(slDir, "sl.interposer.dll"));
                checks.Add(new("NVIDIA DLSS files (Streamline)", sl ? Level.Ok : Level.Warning,
                    sl ? slDir : "Not downloaded. DLSS and Frame Generation stay off without them.", sl ? null : "dlss", "Download"));
                if (gpu is { Vendor: "NVIDIA" } && NvShaderHeap() is { } heap)
                    checks.Add(new("NVIDIA shader heap", heap.Ok ? Level.Ok : Level.Warning, heap.Detail, heap.Ok ? null : "nvheap", "Raise to 2 GB"));
            }
        }
        if (inputs.GameDirectory is { } dir && (runner || inputs.Trainer))
        {
            bool hook = File.Exists(Path.Combine(dir, "shvi", "shvi_core.dll")) && File.Exists(Path.Combine(dir, "shvi", "plugins", "trainer.asi"));
            checks.Add(new("ScriptHook VI trainer (optional)", hook || !inputs.Trainer ? Level.Ok : Level.Warning,
                hook ? "Installed · F4 in offline story mode" : "Not installed", hook ? null : "trainer", "Install"));
        }

        // Space for the shader cache
        string cacheRoot = inputs.CacheFolder.Length > 0 ? inputs.CacheFolder : OmegaPaths.Root;
        long? free = FreeGb(cacheRoot);
        checks.Add(new("20 GB free for shaders and data", free is null or >= 20 ? Level.Ok : Level.Warning,
            free is { } gb ? $"{gb} GB free on {Path.GetPathRoot(Path.GetFullPath(cacheRoot))}" : "Unknown"));

        // Anti-cheat
        string[] running = AntiCheatProcesses.Where(name => { var p = Process.GetProcessesByName(name); foreach (var x in p) x.Dispose(); return p.Length > 0; }).ToArray();
        checks.Add(new("No anti-cheat game running", running.Length == 0 ? Level.Ok : Level.Warning,
            running.Length == 0 ? "None found" : $"{string.Join(", ", running)} is running. Close it before you play."));
        return checks;
    }

    internal static bool PreviewStreamlinePresent(string folder) =>
        File.Exists(Path.Combine(folder, "sl.interposer.dll")) &&
        File.Exists(Path.Combine(folder, "sl.common.dll"));

    /// The driver's shader heap for the runner's exe names, read with the runner's own
    /// `nv-profile --status` (NVAPI driver settings, no administrator needed). The driver's
    /// default is 512 MiB; with ray tracing the game fills it at about 2,100-2,700 pipelines
    /// and the device is lost with 0x887A0005 and no page fault. A profile of 1-2 GiB stopped
    /// that on five PCs (Darner's nvprofile.rs). Null when it cannot be read (no NVIDIA
    /// driver settings, an older runner without the command): no line then.
    private static (bool Ok, string Detail)? NvShaderHeap()
    {
        if (!File.Exists(RunnerExe)) return null;
        try
        {
            var start = new ProcessStartInfo(RunnerExe)
            {
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
                WorkingDirectory = RunnerDir,
            };
            start.ArgumentList.Add("nv-profile");
            start.ArgumentList.Add("--status");
            using var run = Process.Start(start);
            if (run is null) return null;
            var output = run.StandardOutput.ReadToEndAsync();
            _ = run.StandardError.ReadToEndAsync();
            if (!run.WaitForExit(15000)) { try { run.Kill(); } catch (InvalidOperationException) { } return null; }
            if (run.ExitCode != 0) return null;
            // "omega.exe: profile \"...\", shader heap 2048 MiB (0x80000000)" or
            // "omega.exe: in no profile, shader heap not set (the driver's 512 MiB)"
            string? line = output.Result.Split('\n').Select(l => l.Trim())
                .FirstOrDefault(l => l.StartsWith("omega.exe:", StringComparison.OrdinalIgnoreCase));
            if (line is null) return null;
            int at = line.IndexOf("shader heap ", StringComparison.Ordinal);
            if (at < 0) return null;
            string rest = line[(at + "shader heap ".Length)..];
            int space = rest.IndexOf(' ');
            if (space > 0 && int.TryParse(rest[..space], NumberStyles.None, CultureInfo.InvariantCulture, out int mb) && rest[space..].StartsWith(" MiB", StringComparison.Ordinal))
                return mb >= 1024
                    ? (true, $"{mb} MiB for the game")
                    : (false, $"{mb} MiB. With ray tracing the game can fill it and stop with 0x887A0005 (device removed). 2 GB fixes that; Windows asks for permission.");
            return (false, "The driver's 512 MiB. With ray tracing the game can fill it and stop with 0x887A0005 (device removed). 2 GB fixes that; Windows asks for permission.");
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or IOException or InvalidOperationException)
        {
            return null;
        }
    }

    private static string? RegistryText(string key, string name)
    {
        try { return Registry.LocalMachine.OpenSubKey(key)?.GetValue(name)?.ToString(); }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { return null; }
    }

    private static string? VcRuntime()
    {
        foreach (var path in new[] { @"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64", @"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\X64" })
        {
            try
            {
                using var key = Registry.LocalMachine.OpenSubKey(path);
                if (key?.GetValue("Installed") is int installed && installed == 1)
                    return key.GetValue("Version")?.ToString()?.TrimStart('v') ?? "installed";
            }
            catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
        }
        return File.Exists(Path.Combine(Environment.SystemDirectory, "vcruntime140_1.dll")) ? "found in System32" : null;
    }

    private static (bool Ok, string Detail) PageFile()
    {
        try
        {
            using var key = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management");
            if (key?.GetValue("PagingFiles") is not string[] files)
                return (true, "Could not read the page file setting");
            var entries = files.Where(f => !string.IsNullOrWhiteSpace(f)).ToArray();
            if (entries.Length == 0)
                return (false, "No page file. Set one of 16 GB or more.");
            long maxMb = 0;
            foreach (var entry in entries)
            {
                var parts = entry.Split(' ', StringSplitOptions.RemoveEmptyEntries);
                if (parts.Length < 3 || !long.TryParse(parts[2], out long max) || max == 0)
                    return (true, "Managed by Windows");
                maxMb += max;
            }
            return maxMb >= 16384 ? (true, $"Up to {maxMb / 1024} GB") : (false, $"Up to {maxMb / 1024} GB. 16 GB or more is recommended.");
        }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException)
        {
            return (true, "Could not read the page file setting");
        }
    }

    internal readonly record struct Adapter(string Name, string Vendor, long MemoryMb, string DriverVersion, DateTime? DriverDate);

    /// The display adapter with the most memory, from the driver's own registry entries.
    internal static Adapter? BestAdapter()
    {
        Adapter? best = null;
        try
        {
            using var classKey = Registry.LocalMachine.OpenSubKey(@"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
            if (classKey is null) return null;
            foreach (var sub in classKey.GetSubKeyNames().Where(n => n.Length == 4 && n.All(char.IsDigit)))
            {
                try
                {
                    using var key = classKey.OpenSubKey(sub);
                    if (key?.GetValue("DriverDesc") is not string name) continue;
                    long bytes = key.GetValue("HardwareInformation.qwMemorySize") switch
                    {
                        long q => q,
                        byte[] b when b.Length >= 8 => BitConverter.ToInt64(b, 0),
                        byte[] b when b.Length >= 4 => BitConverter.ToUInt32(b, 0),
                        int i => (uint)i,
                        _ => 0,
                    };
                    if (bytes == 0 && key.GetValue("HardwareInformation.MemorySize") is int small) bytes = (uint)small;
                    if (bytes == 0 && key.GetValue("HardwareInformation.MemorySize") is byte[] raw && raw.Length >= 4) bytes = BitConverter.ToUInt32(raw, 0);
                    string provider = (key.GetValue("ProviderName") as string ?? "") + " " + name;
                    string vendor = provider.Contains("NVIDIA", StringComparison.OrdinalIgnoreCase) ? "NVIDIA"
                        : provider.Contains("AMD", StringComparison.OrdinalIgnoreCase) || provider.Contains("Advanced Micro", StringComparison.OrdinalIgnoreCase) || provider.Contains("Radeon", StringComparison.OrdinalIgnoreCase) ? "AMD"
                        : provider.Contains("Intel", StringComparison.OrdinalIgnoreCase) ? "Intel" : (key.GetValue("ProviderName") as string ?? "Unknown");
                    if (name.Contains("Microsoft Basic", StringComparison.OrdinalIgnoreCase) || name.Contains("Remote", StringComparison.OrdinalIgnoreCase)) continue;
                    DateTime? date = DateTime.TryParseExact(key.GetValue("DriverDate") as string, ["M-d-yyyy", "MM-dd-yyyy"],
                        CultureInfo.InvariantCulture, DateTimeStyles.None, out var parsed) ? parsed : null;
                    var adapter = new Adapter(name, vendor, bytes / (1024 * 1024), key.GetValue("DriverVersion") as string ?? "unknown", date);
                    if (best is null || adapter.MemoryMb > best.Value.MemoryMb) best = adapter;
                }
                catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
            }
        }
        catch (Exception e) when (e is System.Security.SecurityException or UnauthorizedAccessException or IOException) { }
        return best;
    }

    /// Windows' driver version 32.0.15.6094 is NVIDIA's 560.94: the last five digits.
    private static string? NvidiaDriverVersion(string windowsVersion)
    {
        var digits = new string(windowsVersion.Where(char.IsDigit).ToArray());
        return digits.Length >= 5 ? $"{int.Parse(digits[^5..^2], CultureInfo.InvariantCulture)}.{digits[^2..]}" : null;
    }

    private static string? RunText(string file, params string[] args)
    {
        var start = new ProcessStartInfo(file) { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true };
        foreach (var arg in args) start.ArgumentList.Add(arg);
        try
        {
            using var process = Process.Start(start);
            if (process is null) return null;
            var output = process.StandardOutput.ReadToEndAsync();
            _ = process.StandardError.ReadToEndAsync();
            if (!process.WaitForExit(8000)) { process.Kill(true); return null; }
            return process.ExitCode == 0 ? output.Result : null;
        }
        catch (Exception e) when (e is System.ComponentModel.Win32Exception or InvalidOperationException or IOException) { return null; }
    }

    private static string? DotnetSdk()
    {
        string? list = RunText("dotnet", "--list-sdks");
        return list?.Split('\n').Select(l => l.Trim().Split(' ')[0]).Where(v => v.StartsWith("10.", StringComparison.Ordinal)).LastOrDefault();
    }

    private static string? OnPath(string exe) =>
        (Environment.GetEnvironmentVariable("PATH") ?? "").Split(';', StringSplitOptions.RemoveEmptyEntries)
            .Select(dir => { try { return Path.Combine(dir.Trim('"'), exe); } catch (ArgumentException) { return ""; } })
            .FirstOrDefault(File.Exists);

    /// cargo on PATH, in rustup's folder, or in an omega-tools folder beside the checkout
    /// (victory-tools before the rename; the same places the update looks).
    private static string? FindCargo(string? repo)
    {
        if (OnPath("cargo.exe") is { } path) return path;
        string rustup = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".cargo", "bin", "cargo.exe");
        if (File.Exists(rustup)) return rustup;
        var places = new List<string>();
        foreach (string name in new[] { "OMEGA_TOOLS", "VICTORY_TOOLS" })
            if (Environment.GetEnvironmentVariable(name) is { Length: > 0 } tools) places.Add(tools);
        for (var dir = repo is null ? null : Directory.GetParent(repo); dir is not null; dir = dir.Parent)
            places.AddRange([Path.Combine(dir.FullName, "omega-tools"), Path.Combine(dir.FullName, "victory-tools")]);
        return places.Select(p => Path.Combine(p, "cargo", "bin", "cargo.exe")).FirstOrDefault(File.Exists);
    }

    private static long? FreeGb(string path)
    {
        try
        {
            string? root = Path.GetPathRoot(Path.GetFullPath(path));
            return root is null ? null : new DriveInfo(root).AvailableFreeSpace / (1024L * 1024 * 1024);
        }
        catch (Exception e) when (e is IOException or ArgumentException or UnauthorizedAccessException) { return null; }
    }
}
