using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json.Nodes;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string TrueKeysDemoRoot(string gameFolder)
    {
        string primary = Path.Combine(Path.GetPathRoot(gameFolder)!, "Omega", "truekeys-demo");
        string? recorded = ReadLinesIfPresent(Path.Combine(primary, "ready.txt"))?.FirstOrDefault();
        if (PlayerProfiles.Active == 0 && (recorded is null || string.Equals(recorded, gameFolder, StringComparison.OrdinalIgnoreCase)))
            return primary;
        string key = Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(gameFolder.ToUpperInvariant())))[..12];
        return $"{primary}-p{PlayerProfiles.Active + 1}-{key}";
    }

    private static object TrueKeysState(string? gameFolder, bool canLaunch) => new
    {
        canLaunch,
        installed = gameFolder is not null && File.Exists(Path.Combine(TrueKeysDemoRoot(gameFolder), "ready.txt")),
    };

    private object? OpenTrueKeysBindings()
    {
        if (GamePath() is not { } game) return null;
        string ini = Path.Combine(TrueKeysDemoRoot(Path.GetDirectoryName(game)!), "game", "truekeys.ini");
        if (!File.Exists(ini)) return new { toast = "Install the TrueKeys demo first." };
        var editor = new ProcessStartInfo("notepad.exe") { UseShellExecute = false };
        editor.ArgumentList.Add(ini);
        Process.Start(editor)?.Dispose();
        return null;
    }

    private async Task<object?> LaunchTrueKeysDemo()
    {
        if (!LaunchIdle || RunnerIsRunning() || updatingMods)
            return new { toast = "Close the game and wait for mod updates before starting the demo." };
        if (GamePath() is not { } game || PreviewRunnerExe() is not { } runner)
            return new { toast = "Choose a game folder and install Omega Runner NG first." };
        if (AntiCheatProcesses.Any(name =>
        {
            var processes = Process.GetProcessesByName(name);
            foreach (var process in processes) process.Dispose();
            return processes.Length > 0;
        }))
            return new { toast = "Close the running anti-cheat game before starting Omega." };

        launchPending = true;
        statusNote = "Preparing the TrueKeys demo…";
        PushState();
        string? script = null;
        bool handedOff = false;
        try
        {
            string folder = Path.GetDirectoryName(game)!;
            Directory.CreateDirectory(StateDir);
            script = Path.Combine(StateDir, $"truekeys-setup-{Guid.NewGuid():N}.ps1");
            using (var source = typeof(Backend).Assembly.GetManifestResourceStream("truekeys-demo.ps1")
                ?? throw new IOException("The launcher is missing its TrueKeys setup script."))
            using (var dest = File.Open(script, FileMode.CreateNew, FileAccess.Write))
                source.CopyTo(dest);

            var setup = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "WindowsPowerShell", "v1.0", "powershell.exe"))
            {
                UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
                StandardOutputEncoding = Encoding.UTF8,
            };
            setup.Environment.Remove("PSModulePath");
            foreach (string arg in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
                script, "-GameFolder", folder, "-DemoRoot", TrueKeysDemoRoot(folder), "-LaunchPlan" })
                setup.ArgumentList.Add(arg);

            using var process = Process.Start(setup) ?? throw new IOException("Could not start TrueKeys setup.");
            var output = process.StandardOutput.ReadToEndAsync();
            var errors = process.StandardError.ReadToEndAsync();
            using var timeout = new CancellationTokenSource(TimeSpan.FromMinutes(4));
            try { await process.WaitForExitAsync(timeout.Token); }
            catch (OperationCanceledException)
            {
                try { process.Kill(entireProcessTree: true); } catch (InvalidOperationException) { }
                throw new IOException("TrueKeys setup timed out.");
            }
            string planText = await output;
            string stderr = await errors;
            await File.WriteAllTextAsync(Path.Combine(StateDir, "truekeys-setup.log"), planText + Environment.NewLine + stderr);
            if (process.ExitCode != 0)
                throw new IOException("TrueKeys setup failed. See truekeys-setup.log in Open logs.");
            if (JsonNode.Parse(planText) is not JsonObject plan ||
                !string.Equals(plan["Runner"]?.GetValue<string>(), runner, StringComparison.OrdinalIgnoreCase) ||
                plan["Arguments"] is not JsonArray args || plan["Environment"] is not JsonObject env)
                throw new IOException("The installed runner changed during TrueKeys setup. Try again.");
            if (RunnerIsRunning()) throw new IOException("Another game opened during TrueKeys setup.");

            var launch = new ProcessStartInfo(runner)
            {
                WorkingDirectory = Path.GetDirectoryName(runner)!, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (var arg in args) launch.ArgumentList.Add(arg!.GetValue<string>());
            foreach (var pair in env) launch.Environment[pair.Key] = pair.Value?.GetValue<string>();
            if (Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DRY_RUN") == "1")
            {
                File.WriteAllLines(Path.Combine(StateDir, "dry-run.txt"), [launch.FileName, .. launch.ArgumentList]);
                statusNote = null;
                return new { toast = "TrueKeys launch arguments written to dry-run.txt." };
            }
            TrackRun(launch);
            handedOff = true;
            return null;
        }
        catch (Exception error)
        {
            statusNote = null;
            return new { toast = error.Message };
        }
        finally
        {
            if (script is not null)
            {
                try { File.Delete(script); } catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
            }
            if (!handedOff)
            {
                launchPending = false;
                statusNote = null;
            }
            PushState();
        }
    }
}
