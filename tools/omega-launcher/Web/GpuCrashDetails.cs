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
        try
        {
            if (log is null || !File.Exists(log)) return false;
            using var stream = new FileStream(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            stream.Seek(-Math.Min(stream.Length, 1 << 20), SeekOrigin.End);
            using var reader = new StreamReader(stream);
            return reader.ReadToEnd().Contains("host GPU failure:", StringComparison.Ordinal);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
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
