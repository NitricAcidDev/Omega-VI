using System.Diagnostics;
using System.Runtime.InteropServices;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static bool BenchSpotsInstalled => ModFilePresent(Path.Combine(KeroseneMods, BenchSpots.Plugin));

    private static string? BenchSpotSource()
    {
        if (Path.GetDirectoryName(PreviewRunnerExe()) is not { } slot) return null;
        string source = BenchSpots.Source(slot);
        return EnsureSlotFile(source, BenchSpots.Plugin) ? source : null;
    }

    private object? SetBenchSpots(bool on)
    {
        if (!LaunchIdle || updatingMods || RunnerIsRunning())
            return new { toast = "Close the game and finish any mod updates first." };
        if (on && !KeroseneInstalled)
            return new { toast = "Install Kerosene on the Mods page first." };
        string? source = on ? BenchSpotSource() : null;
        if (on && source is null)
            return new { toast = "Update the runner to a version that includes Bench spots." };
        try
        {
            BenchSpots.Sync(KeroseneMods, source, on, File.Exists(Path.Combine(KeroseneMods, "Kerosene.asi")));
            return null;
        }
        finally { PushState(); }
    }

    private object ListBenchSpots() => BenchSpots.List(BenchmarksFolder).Select(spot => new
    {
        name = spot.Name, camera = spot.Camera, hour = spot.Hour, weather = spot.Weather, canAdd = DeveloperLauncher.RunsFrom(repo),
    }).ToArray();

    private static object CopyBenchSpot(string name)
    {
        try
        {
            Clipboard.SetText(BenchSpots.Get(BenchmarksFolder, name).Text);
            return new { toast = "Coordinates copied." };
        }
        catch (ExternalException) { return new { toast = "Could not reach the clipboard." }; }
    }

    private static object? OpenBenchSpot(string name)
    {
        string folder = BenchSpots.Get(BenchmarksFolder, name).Folder;
        Process.Start(new ProcessStartInfo(folder) { UseShellExecute = true })?.Dispose();
        return null;
    }

    private object RenameBenchSpot(string name, string next)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before renaming a spot." };
        try
        {
            BenchSpotFiles.Rename(BenchmarksFolder, name, next.Trim().ToLowerInvariant());
            return new { toast = "Spot renamed.", spotsChanged = true };
        }
        catch (IOException error) { return new { toast = error.Message, spotsChanged = true }; }
    }

    private object AddBenchSpotToRepo(string name, bool replace)
    {
        if (!DeveloperLauncher.RunsFrom(repo)) return new { toast = "This launcher is not inside an Omega checkout." };
        try
        {
            return BenchSpotFiles.AddToRepo(BenchmarksFolder, name, repo!, Environment.UserName, replace)
                ? new { toast = $"Files are in bench\\custom\\{name}, ready to commit." }
                : new
                {
                    confirm = new
                    {
                        title = $"Replace “{name}” in the repository?",
                        text = "bench\\custom already has a different spot with this name.",
                        yes = "Replace", cmd = "benchSpotRepo", args = new { name, replace = true },
                    },
                };
        }
        catch (IOException error) { return new { toast = error.Message }; }
    }

    private object DeleteBenchSpot(string name)
    {
        if (!LaunchIdle || RunnerIsRunning()) return new { toast = "Close the game before deleting a spot." };
        BenchSpots.Delete(BenchmarksFolder, name);
        return new { toast = "Spot deleted.", spotsChanged = true };
    }
}
