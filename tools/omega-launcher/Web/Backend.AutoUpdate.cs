using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Stable releases install themselves when the launcher opens: the same download, checks and
/// rollback as Update now (UpdateWindow.Standalone.cs), without the click. A release found
/// later, while the launcher is in use, waits for the next start, and nothing starts beside a
/// game, a warm-up or another install. The switch is on the Updates card (Stable only).
internal sealed partial class Backend
{
    private static string AutoUpdateFile => Path.Combine(Path.GetDirectoryName(UpdateChannelFile)!, "auto-updates.json");
    /// The release tried last and when ("v1.7.1 2026-12-22T15:00:00Z").
    private static string AutoUpdateTryFile => Path.Combine(Path.GetDirectoryName(UpdateChannelFile)!, "auto-update-try.txt");
    private bool autoUpdates = ReadBooleanSetting(AutoUpdateFile, true);
    /// Only the check made when the launcher opens may start an update.
    private bool openingCheck = true;

    /// OMEGA_AUTO_UPDATE=0 turns it off for scripts; 1 also allows it in a screenshot run.
    private bool AutoUpdatesAllowed => PreviewMode && autoUpdates && Environment.GetEnvironmentVariable("OMEGA_AUTO_UPDATE") switch
    {
        "0" => false,
        "1" => true,
        _ => !window.ScreenshotMode && Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DRY_RUN") != "1",
    };

    private object? SetAutoUpdates(bool enabled)
    {
        WritePreviewFile(AutoUpdateFile, [enabled ? "true" : "false"]);
        autoUpdates = enabled;
        CheckForUpdates();
        return null;
    }

    private static string? LastAutoUpdate()
    {
        try { return File.Exists(AutoUpdateTryFile) ? File.ReadAllText(AutoUpdateTryFile).Trim() : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    /// What the Updates card adds about a waiting release.
    private string AutoUpdateNote(string tag)
    {
        if (!AutoUpdatesAllowed) return "";
        string? last = LastAutoUpdate();
        return UpdateVersions.InstallsItself(tag, ReleaseVersion, last, DateTimeOffset.UtcNow) ? " · installs by itself when the launcher opens"
            : UpdateVersions.TriedLately(tag, last, DateTimeOffset.UtcNow) ? " · the automatic update did not finish, select Update now to try again" : "";
    }

    /// Installs the release found as the launcher opened, once the mod updates are done.
    private async Task InstallOnOpening(string tag)
    {
        for (int waited = 0; updatingMods || checkingModUpdates; waited++)
        {
            if (waited == 120) return;
            await Task.Delay(1000);
        }
        // The player may have started something, or changed the channel or the switch, meanwhile.
        if (window.IsDisposed || nightlyUpdates || stableRelease != tag || !AutoUpdatesAllowed || !LaunchIdle || verifying ||
            fixing is not null || RunnerIsRunning() ||
            !UpdateVersions.InstallsItself(tag, ReleaseVersion, LastAutoUpdate(), DateTimeOffset.UtcNow))
            return;
        try { await StartStableSetup(tag, runnerOnly: false, automatic: true); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            runnerInstallText = "The automatic update did not start. " + e.Message;
            PushState();
        }
    }
}
