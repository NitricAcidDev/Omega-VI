using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Win32;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The PS5 Pro choice beside Series X and Series S: Series X with higher graphics settings written
/// on top, Ray Reconstruction on and Reflex Boost on NVIDIA cards, Raw reflections on RTX ones. It is a list of settings, with
/// no runner code of its own. What the player had before is kept beside the settings and put back
/// on leaving. The game holds no values for that console, so these are not read from it; none is
/// below the game's own Series X value (ProPreset).
internal sealed partial class Backend
{
    private static string ProRestoreFile => Path.Combine(ProfileRunnerSettings, "ps5-pro-restore.json");

    /// Shown as chosen only on Series X: Series S keeps the higher settings out of sight until
    /// the player leaves PS5 Pro.
    private bool ProActive => settings.SeriesX && File.Exists(ProRestoreFile);

    private object SetProMode(JsonObject args)
    {
        RequirePresetIdle();
        InitializeDefaultSettings();
        var catalog = PreviewCatalog(PreviewRunnerExe());
        if (catalog.Length == 0)
            throw new InvalidOperationException("Install the runner before choosing PS5 Pro.");
        bool on = Bool(args, "on");
        var saved = File.Exists(ProRestoreFile)
            ? JsonSerializer.Deserialize<Dictionary<string, string>>(File.ReadAllText(ProRestoreFile)) : null;

        var target = new Dictionary<string, string>(ProPreset.Detail, StringComparer.Ordinal);
        if (VideoCard().Nvidia)
        {
            target["ray_reconstruction"] = "on";
            target["reflex"] = "boost";
        }
        if (RtxCard()) target["raw_reflections"] = "on";
        if (VideoCard().RayRegen) target["ray_regeneration"] = "on";

        if (on)
        {
            // A second choice of PS5 Pro keeps the first copy, the player's own settings.
            // A row an earlier launcher's PS5 Pro did not write joins it as it is now.
            saved ??= new(StringComparer.Ordinal);
            foreach (var row in catalog.Where(row => target.ContainsKey(row.Key))) saved.TryAdd(row.Key, row.Value);
            WritePreviewFile(ProRestoreFile, [JsonSerializer.Serialize(saved)]);
            ApplySavedGraphics(catalog, target, []);
            Set("OMEGA_MENU_CONSOLE", "series-x");
        }
        else
        {
            if (saved is not null)
            {
                // A row the player changed since stays as they left it.
                var restore = catalog.Where(row => saved.ContainsKey(row.Key) &&
                        (target.TryGetValue(row.Key, out var pro) && row.Value == pro ||
                         ProPreset.Earlier.Contains((row.Key, row.Value))))
                    .ToDictionary(row => row.Key, row => saved[row.Key], StringComparer.Ordinal);
                ApplySavedGraphics(catalog, restore, []);
                File.Delete(ProRestoreFile);
            }
            string console = Str(args, "console");
            if (console is "series-x" or "series-s") Set("OMEGA_MENU_CONSOLE", console);
        }
        window.Emit("values", Values());
        PushState();
        return new { toast = on ? "PS5 Pro settings applied for the next launch." : "PS5 Pro settings removed.",
            qualityPresetsChanged = true };
    }

    /// An earlier launcher's PS5 Pro wrote volumetrics and water quality below the game's own
    /// Series X value (ProPreset.Earlier). While PS5 Pro is chosen, such a row goes back to the
    /// game's value at the launcher's start, so the player need not pick the preset again. A row
    /// with any other value was the player's and stays.
    private void RepairProRows()
    {
        if (!ProActive || launchPending || installingRunner || RunnerIsRunning()) return;
        try
        {
            var catalog = PreviewCatalog(PreviewRunnerExe());
            var repair = catalog.Where(row => ProPreset.Detail.TryGetValue(row.Key, out var pro) && pro.Length == 0 &&
                    ProPreset.Earlier.Contains((row.Key, row.Value)))
                .ToDictionary(row => row.Key, _ => "", StringComparer.Ordinal);
            if (repair.Count != 0) ApplySavedGraphics(catalog, repair, []);
        }
        catch (Exception error)
        {
            System.Diagnostics.Trace.TraceWarning("PS5 Pro rows not repaired: {0}", error.Message);
        }
    }

    /// Whether the card can run Raw reflections. An unknown card counts as one that cannot.
    private static bool RtxCard() => VideoCard().Rtx;

    private static (bool Nvidia, bool Rtx, bool RayRegen, double MemoryGb)? videoCard;

    /// The largest graphics card Windows lists, and whether it is NVIDIA's.
    private static (bool Nvidia, bool Rtx, bool RayRegen, double MemoryGb) VideoCard()
    {
        if (videoCard is { } known) return known;
        (bool Nvidia, bool Rtx, bool RayRegen, double MemoryGb) best = (false, false, false, 0);
        try
        {
            using var adapters = Registry.LocalMachine.OpenSubKey(
                @"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}");
            foreach (string name in adapters?.GetSubKeyNames() ?? [])
            {
                if (!name.All(char.IsAsciiDigit)) continue;
                using var adapter = adapters!.OpenSubKey(name);
                if (adapter?.GetValue("HardwareInformation.qwMemorySize") is not long bytes) continue;
                double gb = bytes / (double)(1L << 30);
                if (gb > best.MemoryGb)
                {
                    var description = adapter.GetValue("DriverDesc") as string;
                    best = (description?.Contains("NVIDIA", StringComparison.OrdinalIgnoreCase) == true,
                        PicturePresets.IsRtx(description), PicturePresets.IsRayRegen(description), gb);
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Security.SecurityException)
        {
            // Unknown card: PS5 Pro then leaves the NVIDIA rows alone and shows no memory figure.
        }
        videoCard = best;
        return best;
    }
}
