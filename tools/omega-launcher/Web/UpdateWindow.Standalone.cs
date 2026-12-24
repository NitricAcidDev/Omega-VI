using System.Diagnostics;
using System.IO.Compression;
using System.Net.Http;
using System.Text.Json;

namespace OmegaLauncher.Web;

internal sealed partial class UpdateWindow
{
    private async Task RunRelease()
    {
        if (portableTarget is null || releaseTag is null) { Fail("Standalone setup has no destination."); return; }
        using var cancel = new CancellationTokenSource(TimeSpan.FromMinutes(15));
        releaseCancel = cancel;
        installingRelease = true;
        string staging = Path.Combine(AppContext.BaseDirectory, "release-" + Guid.NewGuid().ToString("N"));
        try
        {
            Directory.CreateDirectory(staging);
            bool nightly = StandaloneRelease.IsNightlyTag(releaseTag);
            File.WriteAllText(LogFile, $"Omega {(nightly ? "Nightly" : "Stable")} setup, {DateTime.Now:g}{Environment.NewLine}");
            Line("@@step|1");
            ReportRelease("Waiting for the launcher to close", 0.3);
            if (launcherPid > 0)
            {
                Process? original = null;
                try { original = Process.GetProcessById(launcherPid); }
                catch (ArgumentException) { }
                if (original is not null)
                {
                    using (original)
                    using (var wait = CancellationTokenSource.CreateLinkedTokenSource(cancel.Token))
                    {
                        wait.CancelAfter(TimeSpan.FromSeconds(60));
                        await original.WaitForExitAsync(wait.Token);
                    }
                }
            }
            launcherPid = 0;
            if (Launcher.RunnerIsRunning()) throw new IOException("Close the game before installing Omega.");
            Line("@@finish|Ready");

            Line("@@step|2");
            ReportRelease("Checking the published release", 0.05);
            using var client = new HttpClient { Timeout = TimeSpan.FromMinutes(10) };
            client.DefaultRequestHeaders.UserAgent.ParseAdd("Omega-VI-Launcher");
            client.DefaultRequestHeaders.Accept.ParseAdd("application/vnd.github+json");
            var release = await StandaloneRelease.FindAsync(client, releaseTag, cancel.Token);
            bool useBundle = release.Runner is null || (!runnerOnly && release.Launcher is null);
            if (nightly && useBundle)
                throw new InvalidDataException("This Nightly release is incomplete. Check for updates to retry or build locally.");
            string label = nightly ? StandaloneRelease.NightlyLabel(release.Tag[8..], release.Build) : release.Tag;
            string runner = Path.Combine(staging, StandaloneRelease.RunnerAsset);
            string launcher = Path.Combine(staging, StandaloneRelease.LauncherAsset);
            if (useBundle)
            {
                var asset = release.Bundle ?? throw new InvalidDataException(
                    $"{release.Tag} has no complete verified runner download. Use Build from source on Setup.");
                string package = Path.Combine(staging, StandaloneRelease.BundleAsset);
                ReportRelease($"Downloading the {label} bundle", 0.2);
                await StandaloneRelease.DownloadAsync(client, asset, package, cancel.Token);
                using var bundle = ZipFile.OpenRead(package);
                StandaloneRelease.ExtractBundleFile(bundle, RunnerPackage.FileName, runner);
                if (!runnerOnly) StandaloneRelease.ExtractBundleFile(bundle, Launcher.PrimaryExeName, launcher);
            }
            else
            {
                ReportRelease($"Downloading the {label} runner", 0.2);
                await StandaloneRelease.DownloadAsync(client, release.Runner!, runner, cancel.Token);
                if (!runnerOnly)
                {
                    ReportRelease($"Downloading the {label} launcher", 0.6);
                    await StandaloneRelease.DownloadAsync(client, release.Launcher!, launcher, cancel.Token);
                }
            }
            Line($"@@finish|Verified {label}");

            Line("@@step|3");
            ReportRelease("Installing the runner and its runtimes", 0.15);
            string setupLog = Path.Combine(Launcher.StateDir, "runner-setup.log");
            string newLauncher = portableTarget + "." + Guid.NewGuid().ToString("N") + ".pending";
            string backup = newLauncher + ".backup";
            try
            {
                if (!runnerOnly) File.Copy(launcher, newLauncher);
                if (!runnerOnly && RunnerFolder.LocalBuildSelected(RunnerPackage.Root))
                {
                    // Setup → Install still replaces it when the player asks for that.
                    Log("Kept the runner built on this PC; only the launcher was updated.");
                    File.Replace(newLauncher, portableTarget, backup);
                }
                else
                {
                    await Task.Run(() => RunnerPackage.Install(runner, setupLog,
                        () => Launcher.RunnerIsRunning() || cancel.IsCancellationRequested,
                        runnerOnly ? null : () =>
                        {
                            File.Replace(newLauncher, portableTarget, backup);
                        }));
                }
            }
            finally
            {
                DeleteReleaseFile(newLauncher);
                DeleteReleaseFile(backup);
            }
            // The Stable launcher is in place: the roll back to it is done.
            if (!nightly && !runnerOnly) Launcher.SetRollBackPending(false);
            RunnerSlots.Tidy(RunnerPackage.Root, !nightly, Launcher.RunnerIsRunning);
            Line("@@finish|Runner installed");
            Line("@@step|4");
            ReportRelease(runnerOnly ? "Setup complete" : "Launcher updated", 1);
            try { File.WriteAllText(Launcher.UpdatedFile, DateTime.UtcNow.ToString("o") + Environment.NewLine); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { Log(e.Message); }
            Line("@@finish|Complete");
            Line("@@ok|||||" + label);
        }
        catch (Exception e) when (e is IOException or InvalidDataException or UnauthorizedAccessException or
            HttpRequestException or OperationCanceledException or InvalidOperationException or System.ComponentModel.Win32Exception or
            JsonException or KeyNotFoundException or ArgumentException)
        {
            string cause = e is OperationCanceledException ? "Standalone setup was stopped or timed out." : e.Message;
            try { File.AppendAllText(LogFile, "FAILED: " + cause + Environment.NewLine); }
            catch (Exception failure) when (failure is IOException or UnauthorizedAccessException) { }
            Fail(cause);
        }
        finally
        {
            try { if (Directory.Exists(staging)) Directory.Delete(staging, recursive: true); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
            installingRelease = false;
            releaseCancel = null;
            clock.Stop();
        }
        if (status == "ok" && !IsDisposed)
        {
            Pump();
            await Task.Delay(700);
            if (!IsDisposed) HandBack();
        }
    }

    private void ReportRelease(string detail, double fraction)
    {
        try { File.AppendAllText(LogFile, detail + Environment.NewLine); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        Line("@@log|" + detail);
        Line(FormattableString.Invariant($"@@progress|{fraction}|{detail}"));
    }

    private static void DeleteReleaseFile(string path)
    {
        try { File.Delete(path); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }
}
