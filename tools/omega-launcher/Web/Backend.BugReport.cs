using System.Diagnostics;
using System.Text;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// System → Create bug report: one ZIP in a folder the player picks. Nothing is sent anywhere.
internal sealed partial class Backend
{
    /// How the last game run ended, kept so a report made after a restart still has it.
    private static string LastExitFile => Path.Combine(StateDir, "last-exit.txt");

    private static void SaveLastExit(string message)
    {
        try
        {
            Directory.CreateDirectory(StateDir);
            File.WriteAllText(LastExitFile, $"{DateTime.Now:yyyy-MM-dd HH:mm}: {message}");
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Trace.TraceWarning("Could not keep the last exit code: {0}", e.Message);
        }
    }

    private static BugReportMods InstalledMods() => new(KeroseneInstalled, KeroseneMultiInstalled, ViMpInstalled,
        RevivedMpInstalled, MeritlineInstalled, ViseInstalled);

    private object BugReportFiles()
    {
        var files = new List<string> { BugReport.Report, BugReport.Settings, BugReport.Warmup };
        files.AddRange(BugReport.Logs(StateDir, InstalledMods()));
        files.Add(BugReport.Description + " (only if you write something below)");
        return new { files };
    }

    private async Task<object?> SaveBugReport(string description)
    {
        using var dialog = new FolderBrowserDialog
        {
            Description = "Choose where to save the bug report",
            UseDescriptionForTitle = true,
            SelectedPath = Environment.GetFolderPath(Environment.SpecialFolder.DesktopDirectory),
        };
        if (dialog.ShowDialog(window) != DialogResult.OK) return new { saved = false };
        string zip = Path.Combine(dialog.SelectedPath, $"Omega-bug-report-{DateTime.Now:yyyyMMdd-HHmmss}.zip");
        try
        {
            var redactor = new LogRedactor(Identity());
            var mods = InstalledMods();
            var texts = new Dictionary<string, string>
            {
                [BugReport.Report] = BugReportText(),
                [BugReport.Settings] = BugReportSettings(),
                [BugReport.Warmup] = BugReportWarmup(),
            };
            if (description.Trim().Length > 0) texts[BugReport.Description] = description.Trim();
            await Task.Run(() => BugReport.Write(zip, redactor, StateDir, mods, texts));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException
            or System.Security.SecurityException)
        {
            return new { saved = false, toast = "Could not create the bug report. " + e.Message };
        }
        try { Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{zip}\"") { UseShellExecute = false })?.Dispose(); }
        catch (System.ComponentModel.Win32Exception) { }
        return new { saved = true, toast = "Bug report saved. Look through it, then attach it to your report." };
    }

    private RedactionIdentity Identity()
    {
        string? game = GamePath() is { } exe ? Path.GetDirectoryName(exe) : null;
        return new(
            UserName: Environment.UserName,
            MachineName: Environment.MachineName,
            ProfileFolder: Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),
            OmegaFolders: [OmegaPaths.Root, StorageLocation.Custom],
            Checkout: repo,
            GameFolders: [game, settings.Folder],
            // Profile names are the player's own words; the default ones are not.
            OtherNames: PlayerProfiles.Names.Where((name, i) => name != $"Player {i + 1}")
                .Append(Environment.UserDomainName).ToArray<string?>());
    }

    private string BugReportText()
    {
        var text = new StringBuilder(SystemReport());
        string? runner = PreviewRunnerExe();
        text.AppendLine($"Runner: {(runner is null ? "not installed" : Path.GetFileName(Path.GetDirectoryName(runner)))}");
        string exit = "not recorded";
        try { if (File.Exists(LastExitFile)) exit = File.ReadAllText(LastExitFile); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        text.AppendLine($"Last finished run: {exit}");
        if (RunnerIsRunning())
            text.AppendLine("The game was running when this report was made: the game logs are from the current run.");
        return text.ToString();
    }

    private string BugReportSettings()
    {
        var launcher = Values().Where(pair => pair.Value is not null)
            .ToDictionary(pair => pair.Key, pair => pair.Value!.ToString(), StringComparer.Ordinal);
        Dictionary<string, string> runner = [];
        try { runner = ReadKeys(ReadLinesIfPresent(PreviewGraphics) ?? []); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return BugReport.GraphicsSettings(launcher, runner) + $"ray tracing = {RayTracingMode(fileValues)}\n";
    }

    private static string BugReportWarmup()
    {
        var text = new StringBuilder();
        foreach (var run in ReadWarmupRuns())
            text.AppendLine($"{run.When:yyyy-MM-dd HH:mm} {run.Runner}: {run.Result}, pipelines {run.Pipelines}/{run.Total}, " +
                $"shaders cached {run.ShadersCached}, failed {run.ShadersFailed}, took {Took(run.Seconds)}");
        return text.Length > 0 ? text.ToString() : "No warm-up has run.\n";
    }
}
