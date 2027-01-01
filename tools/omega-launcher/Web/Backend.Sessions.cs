using System.Diagnostics;
using System.Globalization;
using System.Text.Json.Nodes;

namespace OmegaLauncher.Web;

/// Session FPS reports (SessionReport.cs): made from the play log when the game closes, kept
/// per player profile.
internal sealed partial class Backend
{
    private static string SessionReportsFile => Path.Combine(ProfileRunnerSettings, "session-reports.json");
    private (DateTime stamp, object state)? sessionsCache;

    private sealed record SessionStart(DateTimeOffset At, Stopwatch Clock, string Runner, string Console, string Output);

    private static SessionStart BeginSession(ProcessStartInfo start)
    {
        string runner = "Unknown";
        try
        {
            if (Path.GetFileName(Path.GetDirectoryName(PreviewRunnerExe())) is { Length: > 0 } slot)
                runner = slot.Replace("Omega-RunnerNG-", "", StringComparison.Ordinal);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        int console = start.ArgumentList.IndexOf("--console");
        string profile = console >= 0 && console + 1 < start.ArgumentList.Count
            ? start.ArgumentList[console + 1] == "series-x" ? "Series X" : "Series S"
            : "Default";
        start.Environment.TryGetValue("LARP_RESOLUTION", out string? output);
        return new(DateTimeOffset.Now, Stopwatch.StartNew(), runner, profile, output ?? "");
    }

    /// Off the UI thread and never throwing: a report must not disturb the end of a run.
    /// Waited for before anything can start the game again and replace the log.
    private static Task RecordSessionAsync(SessionStart session, string log, int exitCode)
    {
        long seconds = (long)session.Clock.Elapsed.TotalSeconds;
        return Task.Run(() =>
        {
            try { PlayLogs.Keep(Path.GetDirectoryName(log)!, log); }
            catch (Exception e) { Trace.TraceWarning("Could not keep the play log: {0}", e.Message); }
            try
            {
                if (SessionLogParser.Read(log) is not { } summary) return;
                string exit = exitCode == 0 ? "Closed normally"
                    : "Ended with error 0x" + exitCode.ToString("X8", CultureInfo.InvariantCulture);
                SessionHistory.Add(SessionReportsFile, new(session.At, seconds,
                    Math.Round(summary.GameplaySeconds / 60, 1), Math.Round(summary.AverageFps, 1),
                    Math.Round(summary.FrameTime99Ms, 1), Math.Round(summary.SlowestFps, 1), exit, session.Runner,
                    summary.Over(SavedSessionSettings(session.Console, session.Output)), summary.Partial,
                    summary.Tests.Length == 0 ? null : summary.Tests));
            }
            catch (Exception e)
            {
                Trace.TraceWarning("Could not make the session report: {0}", e.Message);
            }
        });
    }

    /// Fall back to the launch output and saved graphics choices for what the log does not say.
    private static SessionSettings SavedSessionSettings(string console, string output)
    {
        var values = new Dictionary<string, string>(StringComparer.Ordinal);
        string tracing = "Default";
        try
        {
            if (File.Exists(PreviewGraphics))
                foreach (string line in File.ReadLines(PreviewGraphics))
                    if (PreviewEntry(line) is { } entry) values[entry.Key] = entry.Value;
            tracing = PreviewRt == "off" ? "Off" : "Hardware";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        string Saved(string key) => values.GetValueOrDefault(key) switch
        {
            null or "" or "default" => "Default",
            "on" => "On",
            "off" => "Off",
            { } v => v,
        };
        string upscaler = Saved("upscaler") switch
        {
            "Default" => "Default",
            "Off" => "Game",
            var v => v.ToUpperInvariant(),
        };
        string mode = Saved("upscaler_mode");
        if (mode != "Default") upscaler += ", " + mode;
        return new(console, output.Length == 0 ? "Default" : output, upscaler, tracing, Saved("ray_reconstruction"),
            Saved("raw_reflections"), Saved("frame_generation"), Saved("neural_rendering"));
    }

    private object SessionsState()
    {
        string file = SessionReportsFile;
        DateTime stamp = DateTime.MinValue;
        try { if (File.Exists(file)) stamp = File.GetLastWriteTimeUtc(file); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        if (sessionsCache is { } cached && cached.stamp == stamp) return cached.state;
        var state = SessionHistory.Load(file).Select(r => new
        {
            id = r.Id,
            when = r.Start.ToLocalTime().ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture),
            minutes = Math.Round(r.DurationSeconds / 60.0),
            gameplay = r.GameplayMinutes,
            fps = r.AverageFps,
            p99 = r.FrameTime99Ms,
            slowest = r.SlowestFps,
            exit = r.Exit,
            runner = r.Runner,
            partial = r.Partial,
            settings = r.Settings.Rows().Select(row => new { name = row.Name, value = row.Value }).ToArray(),
            tests = (r.Tests ?? []).Select(t => new
            {
                name = t.Name, rounds = t.Rounds, ms = t.Milliseconds, error = t.Error, off = t.OffFps, on = t.OnFps, verdict = t.Verdict,
            }).ToArray(),
        }).ToArray();
        sessionsCache = (stamp, state);
        return state;
    }

    private object CopySessions(JsonArray? ids)
    {
        var wanted = ids?.Select(i => i?.GetValue<string>()).ToHashSet() ?? [];
        var reports = SessionHistory.Load(SessionReportsFile).Where(r => wanted.Contains(r.Id)).Reverse().ToArray();
        if (reports.Length == 0) return new { toast = "No session to copy." };
        try
        {
            Clipboard.SetText(SessionHistory.Text(reports));
            return new { toast = "Session report copied." };
        }
        catch (System.Runtime.InteropServices.ExternalException) { return new { toast = "Could not reach the clipboard." }; }
    }

    private object ClearSessions()
    {
        try { SessionHistory.Clear(SessionReportsFile); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return new { toast = "Could not clear the history. " + e.Message };
        }
        PushState();
        return new { toast = "Session history cleared." };
    }
}
