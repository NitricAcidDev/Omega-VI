namespace OmegaLauncher;

internal sealed partial class Launcher
{
    /// The Leila launcher by tshado, which inspired the side rail and the launcher-wide notices
    /// (credited in About; the code and look are Omega's own).
    internal const string LeilaUrl = "https://github.com/tshadofr/Leila";

    /// When the runner build about to start has not had its warm-up yet, a line saying the
    /// game may restart once by itself: a new build's first run can stay at about 14 FPS, and
    /// the runner restarts it only then (runner-80). play.ps1 arms that restart while the build's mark (warmed\omega-<first 16 hex
    /// digits of its SHA-256> in the runner's home) is missing, and the runner writes the
    /// mark, so this only explains what follows. A build waiting as omega.next is the one
    /// play.ps1 starts.
    internal static string? NewRunnerNotice()
    {
        try
        {
            string next = Path.Combine(RunnerDir, "omega.next");
            string hash;
            using (var stream = File.OpenRead(File.Exists(next) ? next : RunnerExe))
                hash = Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(stream))[..16].ToLowerInvariant();
            string mark = Path.Combine(OmegaPaths.RunnerHome, "warmed", "omega-" + hash);
            return File.Exists(mark) ? null
                : "New runner build: if its first run is held at a low frame rate, the game restarts once by itself 10 seconds after it loads into the world.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }
}
