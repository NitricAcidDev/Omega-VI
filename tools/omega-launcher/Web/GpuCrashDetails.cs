using System.Diagnostics;

namespace OmegaLauncher.Web;

/// Light GPU crash details for the runs after a graphics failure: most reports of one come
/// without them, and whoever had a failure is the most likely to have the next. The number of
/// clean runs still to go is a file beside the logs, so it outlives a restart of the launcher.
internal static class GpuCrashDetails
{
    internal const string Preference = "OMEGA_GPU_CRASH_AUTO";
    private const string Switch = "LARP_D3D12_DRED";
    private const int CleanRuns = 3;

    private static string FileIn(string folder) => Path.Combine(folder, "gpu-details.txt");

    internal static int RunsLeft(string folder)
    {
        try
        {
            string path = FileIn(folder);
            return File.Exists(path) && int.TryParse(File.ReadAllText(path).Trim(), out int left) && left > 0
                ? Math.Min(left, CleanRuns) : 0;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return 0; }
    }

    /// Turns the light details on for this run if an earlier one asked for them. A value set by
    /// hand in the environment wins. Whether the launcher may note how the run ends.
    internal static bool Apply(ProcessStartInfo start, IReadOnlyDictionary<string, string> preferences, string folder)
    {
        if (start.Environment.ContainsKey(Switch)) return false;
        bool automatic = preferences.GetValueOrDefault(Preference) != "0";
        if (automatic && RunsLeft(folder) > 0) start.Environment[Switch] = "hw";
        else if (!automatic) Write(folder, 0);
        return automatic;
    }

    /// A graphics failure asks for the details, a clean exit counts down, and any other end
    /// (another crash, a run the player stopped) changes nothing.
    internal static void After(string folder, int exitCode, string? log)
    {
        int left = RunsLeft(folder);
        int next = Failed(exitCode, log) ? CleanRuns : exitCode == 0 ? Math.Max(0, left - 1) : left;
        if (next != left) Write(folder, next);
    }

    /// The runner's own report of a graphics failure, or its exit code for one.
    internal static bool Failed(int exitCode, string? log)
    {
        const int deviceRemoved = unchecked((int)0x887A0005);
        if (exitCode == 0) return false;
        if (exitCode == deviceRemoved) return true;
        return Tail(log).Contains("host GPU failure:", StringComparison.Ordinal);
    }

    // Use only the log this launch created. Never read another session's crash report.
    private static string Tail(string? log)
    {
        try
        {
            if (log is null || !File.Exists(log)) return "";
            using var stream = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            bool partial = stream.Length > 1 << 20;
            if (partial) stream.Seek(-(1 << 20), SeekOrigin.End);
            using var reader = new StreamReader(stream);
            if (partial) reader.ReadLine();
            return reader.ReadToEnd();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return ""; }
    }

    internal static string ExitMessage(int exitCode, string? log)
    {
        if (exitCode == 0) return "The game exited.";
        string message = $"The game exited with code {exitCode} (0x{exitCode:X8}).";
        string? detail = Diagnosis(unchecked((uint)exitCode), Tail(log));
        return detail is null ? message : $"{message} {detail}";
    }

    // Adapted from upstream dc9edc06 and fad58950. Only a runner header is evidence.
    // Debug output, quoted title messages and preceding stale reports are unrelated.
    internal static string? Diagnosis(uint code, string tail)
    {
        const string gpu = "larp: host GPU failure: ";
        const string exception = "larp: unhandled exception ";
        const string fault = exception + "0xc0000005 at nvwgf2umx.dll+";
        string? header = null, next = null;
        using var lines = new StringReader(tail);
        while (lines.ReadLine() is { } line)
        {
            if (line.StartsWith(gpu, StringComparison.Ordinal) || line.StartsWith(exception, StringComparison.Ordinal))
            {
                // The title's own reporting breakpoint follows the original access violation.
                const string reporter = exception + "0x80000003 at larp-image-";
                const string site = ".dll+0x22106e0";
                if (line.Length == reporter.Length + 16 + site.Length &&
                    line.StartsWith(reporter, StringComparison.Ordinal) && line.EndsWith(site, StringComparison.Ordinal) &&
                    line.Substring(reporter.Length, 16).All(char.IsAsciiHexDigit)) continue;
                header = line;
                next = null;
            }
            else if (header is not null) next ??= line;
        }
        if (header is null) return null;
        if (header.StartsWith(fault, StringComparison.OrdinalIgnoreCase))
        {
            string offset = header[fault.Length..].Split(' ', 2)[0].ToLowerInvariant();
            if (offset is "0x460b97" or "0xfd8ab9" or "0xb1722c" or "0xb17200" or "0x528d58")
                return $"NVIDIA driver fault at nvwgf2umx.dll+{offset}. This offset matches a reported shader compiler fault on driver 621.47.";
            return null;
        }
        if (code != 0x887A0005 || !header.StartsWith(gpu, StringComparison.Ordinal)) return null;
        const string marker = "; device removed: ";
        int at = header.IndexOf(marker, StringComparison.Ordinal);
        if (at < 0 || BeforeDebug(header).Length <= at) return null;
        string reason = BeforeDebug(header[(at + marker.Length)..]);
        if (!reason.Contains("0x", StringComparison.OrdinalIgnoreCase) && !string.IsNullOrWhiteSpace(reason)
            && header.EndsWith(reason, StringComparison.Ordinal) && next is not null)
        {
            string continuation = BeforeDebug(next);
            if (continuation.Contains(':')) return null;
            reason += " " + continuation;
        }
        if (reason.Contains("; ", StringComparison.Ordinal) || !reason.EndsWith(')')) return null;
        int start = reason.IndexOf(" (0x", StringComparison.Ordinal);
        if (start <= 0 || reason.Length != start + 13 || reason[..start].Contains("0x", StringComparison.OrdinalIgnoreCase)
            || string.IsNullOrWhiteSpace(reason[..start])) return null;
        string hex = reason.Substring(start + 4, 8).ToUpperInvariant();
        if (!hex.StartsWith("887A", StringComparison.Ordinal) || !hex.All(char.IsAsciiHexDigit) || hex == "887A0005") return null;
        string name = hex switch
        {
            "887A0001" => "DXGI_ERROR_INVALID_CALL",
            "887A0006" => "DXGI_ERROR_DEVICE_HUNG",
            "887A0007" => "DXGI_ERROR_DEVICE_RESET",
            "887A0020" => "DXGI_ERROR_DRIVER_INTERNAL_ERROR",
            "887A002B" => "DXGI_ERROR_ACCESS_DENIED",
            _ => "HRESULT",
        };
        return $"Device removal reason was {name} (0x{hex}).";

        static string BeforeDebug(string text) =>
            text.Split(["; debug layer:", "; no debug layer messages"], 2, StringSplitOptions.None)[0];
    }

    private static void Write(string folder, int left)
    {
        try
        {
            if (left == 0) File.Delete(FileIn(folder));
            else
            {
                Directory.CreateDirectory(folder);
                File.WriteAllText(FileIn(folder), left.ToString());
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Trace.TraceWarning("Could not update the GPU crash details: {0}", e.Message);
        }
    }
}
