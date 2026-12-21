using System.Diagnostics;
using System.Reflection.PortableExecutable;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string ViMpRoot => Path.Combine(PreviewRoot, "vi-mp");
    private static string ViMpMods => Path.Combine(ViMpRoot, "mods");
    private static string ViMpProfileRoot => Path.Combine(PlayerProfiles.Root, "vi-mp");
    private static string ViMpData => Path.Combine(ViMpProfileRoot, "data");
    private static string ViMpClient => Path.Combine(ViMpRoot, "vimp.exe");
    private static string ViMpVersionFile => Path.Combine(ViMpRoot, "version.txt");

    private static bool ViMpInstalled =>
        File.Exists(ViMpVersionFile) && File.Exists(ViMpClient) &&
        File.Exists(Path.Combine(ViMpMods, "ViceHook.dll")) &&
        File.Exists(Path.Combine(ViMpMods, "vimp.asi"));

    private bool viMpPending;
    private string? viMpMessage;

    private object? ViMpState()
    {
        if (!PreviewMode) return null;
        bool installed = ViMpInstalled;
        string? version = null;
        try { if (installed) version = File.ReadAllText(ViMpVersionFile).Trim(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return new
        {
            pending = viMpPending,
            installed,
            version,
            canChange = repo is not null && LaunchIdle,
            on = settings.ViMpOn,
            canBrowse = installed && settings.ViMpOn && LaunchIdle && !RunnerIsRunning(),
            text = viMpPending ? "Changing the VI-MP installationâ€¦"
                : viMpMessage ?? (installed
                    ? settings.ViMpOn ? "Open VI-MP from the game’s start screen. Multiplayer uses separate saves." : "Turn on Load VI-MP to use it on the next launch."
                    : "Install VI-MP to enable its freeroam profile."),
        };
    }

    private async Task ChangeViMpAsync(bool remove, string? releaseVersion = null)
    {
        if (repo is null || !LaunchIdle) return;
        if (RunnerIsRunning())
        {
            viMpMessage = "Close the game before changing VI-MP.";
            PushState();
            return;
        }
        bool wasInstalled = ViMpInstalled;
        viMpPending = true;
        viMpMessage = null;
        PushState();
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (string argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy",
                "RemoteSigned", "-File", Path.Combine(repo, "scripts", "Install-ViMp.ps1") })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            else
            {
                releaseVersion ??= modUpdates?.FirstOrDefault(update => update.Id == "viMp" && update.Available)?.Target
                    ?? ReadPinMarker(ViMpVersionFile);
                if (!string.IsNullOrWhiteSpace(releaseVersion))
                {
                    start.ArgumentList.Add("-ReleaseVersion");
                    start.ArgumentList.Add(releaseVersion);
                }
            }
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(Path.Combine(StateDir, "vi-mp.log"), output.Result + Environment.NewLine + errors.Result);
            bool installed = ViMpInstalled;
            if (installer.ExitCode != 0 || (!remove && !installed))
            {
                viMpMessage = "Could not change VI-MP. See vi-mp.log in Open logs.";
                return;
            }

            if (!remove && !wasInstalled && !settings.ViMpOn)
            {
                var before = settings;
                settings = settings with { ViMpOn = true };
                try { SaveSettings(); }
                catch
                {
                    settings = before;
                    throw;
                }
                window.Emit("values", Values());
            }
            viMpMessage = remove
                ? "VI-MP removed. Freeroam data was kept."
                : settings.ViMpOn ? "VI-MP installed and enabled." : "VI-MP installed. Load VI-MP is off.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            viMpMessage = "Could not change VI-MP. " + e.Message;
        }
        finally
        {
            viMpPending = false;
            PushState();
        }
    }

    private Process OpenViMpBrowser(ProcessStartInfo story, int? storyPid = null)
    {
        if (!settings.ViMpOn || !ViMpInstalled)
            throw new InvalidOperationException("Enable and install VI-MP in Mods first.");
        if (GamePath() is not { } game || !ViMpGameSupported(game) || PreviewRunnerExe() is not { } runner)
            throw new InvalidOperationException("VI-MP requires Omega and game build 1.0.2.1.");

        string config = Path.Combine(ViMpProfileRoot, "omega-config.ini");
        string sessionMods = Path.Combine(ViMpProfileRoot, "session-mods");
        Directory.CreateDirectory(sessionMods);
        Directory.CreateDirectory(ViMpData);
        SeedMultiplayerDefaultSave(ViMpData, game);
        SyncGameSettingsTo(ViMpData, game);
        string intro = story.ArgumentList.Contains("-skipToIIS") ? " -- -skipToIIS" : "";
        var managed = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
        {
            ["larp"] = Path.GetDirectoryName(runner)!,
            ["game"] = game,
            ["runtime"] = "custom",
            ["runtime_command"] = $"\"{runner}\" run {{game}} --execute --console {(settings.SeriesX ? "series-x" : "series-s")}{intro}",
            ["runtime_mods"] = sessionMods,
            ["vicehook"] = Path.Combine(ViMpMods, "ViceHook.dll"),
            ["asi"] = Path.Combine(ViMpMods, "vimp.asi"),
            ["auto_update"] = "off",
        };
        var sections = Regex.Split(File.Exists(config) ? File.ReadAllText(config) : "",
            @"(?m)(?=^[ \t]*\[[^\r\n]+\])", RegexOptions.CultureInvariant);
        int section = Array.FindIndex(sections, text => Regex.IsMatch(text, @"^\s*\[vimp\]",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant));
        var settingsLines = managed.Select(pair => $"{pair.Key}={pair.Value}");
        if (section >= 0)
        {
            var kept = sections[section].Split('\n').Skip(1)
                .Where(line => !managed.ContainsKey(line.Split('=', 2)[0].Trim()));
            sections[section] = "[vimp]\n" + string.Join('\n', settingsLines.Concat(kept)).TrimEnd() + "\n\n";
        }
        string contents = section < 0
            ? "[vimp]\n" + string.Join('\n', settingsLines) + "\n\n" + string.Concat(sections)
            : string.Concat(sections);
        string pending = config + "." + Guid.NewGuid().ToString("N") + ".part";
        try
        {
            File.WriteAllText(pending, contents);
            File.Move(pending, config, overwrite: true);
        }
        finally { File.Delete(pending); }

        var start = new ProcessStartInfo(ViMpClient)
        {
            WorkingDirectory = ViMpRoot,
            UseShellExecute = false,
            CreateNoWindow = true,
        };
        foreach (var pair in story.Environment) start.Environment[pair.Key] = pair.Value;
        start.Environment.Remove("OMEGA_PREVIEW_RESTART_REQUEST");
        start.Environment.Remove("OMEGA_CUSTOM_MODS_DIR");
        start.Environment["VIMP_CONFIG"] = config;
        start.Environment.Remove("OMEGA_VI_MP_STORY_PID");
        if (storyPid is { } pid)
            start.Environment["OMEGA_VI_MP_STORY_PID"] = pid.ToString(System.Globalization.CultureInfo.InvariantCulture);
        start.Environment["VIMP_LOG_UPLOAD"] = "0";
        // Discord presence: VI-MP writes its log (server name, who is in) into the session mods folder.
        start.Environment["OMEGA_PRESENCE_MODE"] = "vimp";
        start.Environment["OMEGA_OFFLINE_SESSION"] = "0";
        start.Environment["OMEGA_SESSION_MULTIPLAYER"] = "1";
        start.Environment["OMEGA_PRESENCE_LOG_DIR"] = sessionMods;
        start.Environment["LARP_DATA_DIR"] = ViMpData;
        start.Environment["LARP_MODS_DIR"] = sessionMods;
        start.Environment["LARP_NO_MODS"] = "0";
        start.Environment["OMEGA_START_MENU"] = "0";
        start.Environment["OMEGA_PLAYTIME"] = "1";
        start.Environment["OMEGA_PREVIEW_TRAINER"] = "0";
        start.Environment["OMEGA_COOP_PADS"] = "0";
        start.Environment["OMEGA_PREVIEW_KEROSENE_MP"] = "0";
        start.Environment["OMEGA_PREVIEW_VI_MP"] = "0";
        return Process.Start(start) ?? throw new IOException("Could not start VI-MP.");
    }

    private async Task WatchViMpHandoff(ProcessStartInfo story, Process run, string request)
    {
        string ready = request + ".ready";
        while (!run.HasExited)
        {
            await Task.Delay(150);
            try
            {
                if (run.HasExited || !File.Exists(request)) continue;
                string value = File.ReadAllText(request).Trim();
                const string prefix = "vi-mp:";
                if (!value.StartsWith(prefix, StringComparison.Ordinal) ||
                    !int.TryParse(value.AsSpan(prefix.Length), out int pid) || pid <= 0)
                    continue;
                File.Delete(request);
                try
                {
                    using var browser = OpenViMpBrowser(story, pid);
                    var started = Stopwatch.StartNew();
                    while (!run.HasExited && started.Elapsed < TimeSpan.FromSeconds(20))
                    {
                        browser.Refresh();
                        if (browser.HasExited) break;
                        if (browser.MainWindowHandle != IntPtr.Zero)
                        {
                            File.WriteAllText(ready, "1");
                            return;
                        }
                        await Task.Delay(150);
                    }
                    throw new IOException("The client did not show a window.");
                }
                catch (Exception error)
                {
                    try { File.WriteAllText(ready, "0"); }
                    catch (IOException) { }
                    window.Emit("toast", "VI-MP did not open. Omega is still running. " + error.Message);
                }
            }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException)
            {
                window.Emit("toast", "Could not read the VI-MP handoff. " + error.Message);
            }
        }
    }

    private static bool ViMpGameSupported(string exe)
    {
        try
        {
            using var image = new PEReader(File.OpenRead(exe));
            return image.PEHeaders.CoffHeader.TimeDateStamp == 1794606036;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or BadImageFormatException)
        {
            return false;
        }
    }
}
