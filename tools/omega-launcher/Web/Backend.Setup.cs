using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private const string ReleasesUrl = "https://github.com/NitricAcidDev/Omega-VI/releases";
    private const string CommitsApi = "https://api.github.com/repos/NitricAcidDev/Omega-VI";
    private static readonly HttpClient UpdateClient = new() { Timeout = TimeSpan.FromSeconds(12) };
    private static string ManagedCheckout => Path.Combine(OmegaPaths.Root, "launcher-source");
    private static string BundledRunner => Path.Combine(AppContext.BaseDirectory, RunnerPackage.FileName);
    private static string RunnerSetupLog => Path.Combine(StateDir, "runner-setup.log");
    private bool installingRunner;
    private string? runnerInstallText;

    private object SetupState(string? runner) => new
    {
        installed = runner is not null,
        version = runner is null ? null : RunnerPackage.DisplayVersion(runner),
        bundled = File.Exists(BundledRunner),
        busy = installingRunner,
        canInstall = PreviewMode && LaunchIdle && !RunnerIsRunning(),
        text = runnerInstallText,
        hasLog = File.Exists(RunnerSetupLog),
    };

    private object? StartPortableUpdate(string? releaseTag, string? sourceRef, bool runnerOnly)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        if (Environment.ProcessPath is not { } executable)
            return new { toast = "Could not locate the standalone launcher." };
        string folder = Path.GetDirectoryName(executable)!;
        if (UpdateWindow.Start(ManagedCheckout, folder, overwrite: false, rebuildOnly: false,
            portableTarget: executable, releaseTag: releaseTag, sourceRef: sourceRef, runnerOnly: runnerOnly) is { } error)
            return new { toast = "Could not start standalone setup. " + error };
        installingRunner = true;
        window.OnUi(window.Close);
        return null;
    }

    private async Task<object?> StartStableSetup(string requested, bool runnerOnly, bool fromSource = false)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        installingRunner = true;
        runnerInstallText = "Finding the published Omega files…";
        PushState();
        StandaloneRelease.Release release;
        try
        {
            using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(20) };
            client.DefaultRequestHeaders.UserAgent.ParseAdd("Omega-VI-Launcher");
            release = await StandaloneRelease.FindAsync(client, requested, CancellationToken.None);
        }
        catch (Exception error) when (error is HttpRequestException or JsonException or TaskCanceledException or
            KeyNotFoundException or InvalidDataException or InvalidOperationException)
        {
            runnerInstallText = "Could not find the Stable download. " + error.Message;
            return new { toast = runnerInstallText };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
        bool hasFiles = (release.Runner is not null && (runnerOnly || release.Launcher is not null)) || release.Bundle is not null;
        return fromSource || !hasFiles
            ? StartPortableUpdate(null, release.Tag, runnerOnly)
            : StartPortableUpdate(release.Tag, null, runnerOnly);
    }

    private async Task<object?> SetUpRunner(bool fromSource, bool repair)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        if (nightlyUpdates)
            return repo is null ? StartPortableUpdate(null, "Main", runnerOnly: false)
                : await StartUpdate(overwrite: false, confirmed: true, rebuild: true);
        if (!fromSource && !repair && File.Exists(BundledRunner))
            return await InstallRunnerPackage(bundled: true);
        return await StartStableSetup("latest", runnerOnly: true, fromSource: fromSource);
    }

    private async Task<object?> InstallRunnerPackage(bool bundled)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game and wait for other installs to finish." };
        string path = BundledRunner;
        if (!bundled)
        {
            using var dialog = new OpenFileDialog
            {
                Title = "Choose the Omega Runner NG package", Filter = "Runner packages (*.zip)|*.zip", CheckFileExists = true,
            };
            if (dialog.ShowDialog(window) != DialogResult.OK) return null;
            path = dialog.FileName;
        }
        if (!File.Exists(path)) return new { toast = "The runner package is missing. Download it from Releases." };
        installingRunner = true;
        runnerInstallText = "Installing the runner and checking its runtimesâ€¦";
        PushState();
        try
        {
            Directory.CreateDirectory(StateDir);
            if (File.Exists(RunnerSetupLog)) File.Delete(RunnerSetupLog);
            await Task.Run(() => RunnerPackage.Install(path, RunnerSetupLog, RunnerIsRunning));
            runnerInstallText = "Runner installed. Choose your game folder, then launch from Home.";
            _ = RunChecksAsync();
        }
        catch (Exception error) when (error is IOException or InvalidDataException or UnauthorizedAccessException or
            InvalidOperationException or JsonException or System.ComponentModel.Win32Exception)
        {
            runnerInstallText = error.Message;
            return new { toast = runnerInstallText };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
        return new { toast = "Omega Runner NG installed." };
    }

    private async Task<object?> RepairRunnerPackage()
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before repairing the runner." };
        if (PreviewRunnerExe() is not { } runner) return await SetUpRunner(fromSource: false, repair: true);

        installingRunner = true;
        runnerInstallText = "Checking installed runner filesâ€¦";
        PushState();
        try
        {
            await Task.Run(() => RunnerPackage.Verify(runner));
            runnerInstallText = "The installed runner passed verification.";
            return new { toast = runnerInstallText };
        }
        catch (Exception error) when (error is IOException or InvalidDataException or UnauthorizedAccessException or
            JsonException or InvalidOperationException or KeyNotFoundException or ArgumentException)
        {
            runnerInstallText = "Repair needed. " + error.Message;
            return new { confirm = new { title = "Repair the runner", text = runnerInstallText +
                "\nDownload and reinstall the runner for this update channel?",
                yes = "Repair", no = "Cancel", cmd = "setupRunner", args = new { repair = true } } };
        }
        finally
        {
            installingRunner = false;
            PushState();
        }
    }

    private static HttpRequestMessage UpdateRequest(string path)
    {
        var request = new HttpRequestMessage(HttpMethod.Get, CommitsApi + path);
        request.Headers.UserAgent.ParseAdd("Omega-VI-Launcher");
        request.Headers.Accept.ParseAdd("application/vnd.github+json");
        return request;
    }

    private static async Task<string?> LatestStableReleaseAsync()
    {
        using var request = UpdateRequest("/releases/latest");
        using var response = await UpdateClient.SendAsync(request);
        if (response.StatusCode == HttpStatusCode.NotFound) return null;
        response.EnsureSuccessStatusCode();
        using var result = JsonDocument.Parse(await response.Content.ReadAsStreamAsync());
        return result.RootElement.GetProperty("tag_name").GetString();
    }

    private static async Task<int?> ComparePublishedCommitsAsync(string? built)
    {
        if (built is null || !Regex.IsMatch(built, @"\A[0-9a-fA-F]{7,40}\z")) return null;
        using var request = UpdateRequest($"/compare/{built}...Main?per_page=1");
        using var response = await UpdateClient.SendAsync(request);
        if (response.StatusCode == HttpStatusCode.NotFound) return null;
        response.EnsureSuccessStatusCode();
        using var result = JsonDocument.Parse(await response.Content.ReadAsStreamAsync());
        string? status = result.RootElement.GetProperty("status").GetString();
        return status switch
        {
            "ahead" => result.RootElement.GetProperty("ahead_by").GetInt32(),
            "identical" or "behind" => 0,
            _ => null,
        };
    }
}
