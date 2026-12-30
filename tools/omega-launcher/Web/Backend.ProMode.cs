using System.Text.Json;
using System.Text.Json.Nodes;
using Microsoft.Win32;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The PS5 Pro choice beside Series X and Series S: Series X with higher graphics settings written
/// on top, Ray Reconstruction on and Reflex Boost on NVIDIA cards, Raw reflections on RTX ones. It is a list of settings, with
/// no runner code of its own. What the player had before is kept beside the settings and put back
/// on leaving. The values were adapted from recompdev/tequila v0.3.0 (GPL-3.0) and LMB v0.6.3.
internal sealed partial class Backend
{
    private static string ProRestoreFile => Path.Combine(ProfileRunnerSettings, "ps5-pro-restore.json");

    private static readonly Dictionary<string, string> ProDetail = ProValues(
        ("ultra", "bvh_quality vehicle_max_texture_quality reflection_quality ped_max_texture_quality " +
            "ped_prop_max_texture_quality"),
        ("high", "global_illumination_quality mirror_quality directional_shadow_quality " +
            "local_shadow_quality shadow_soft_shadows lighting_quality particle_quality subsurface_scatter_quality " +
            "tessellation texture_quality water_quality decal_quality deepsurface_quality fur_display_quality " +
            "hair_gpu_memory_budget hair_simulation_quality volumetrics_quality texture_streaming_quality " +
            "weapon_max_texture_quality " +
            "pom_quality shadow_alpha_shadow_quality shadow_grass_shadows water_lighting_quality " +
            "water_simulation_quality water_surface_wave_sim_quality"),
        ("medium", "volumetrics_lighting_quality timecycle_quality"),
        ("low", "rt_directional_shadows"),
        ("on", "rt_lod_light_shadows rt_dynamic_shadows async_compute_enabled damage_models_enabled " +
            "shadow_alpha_tinted_shadows shadow_long_shadows shadow_particle_shadows " +
            "volumetrics_raymarch_resolution_unclamped map_msaa full_reflections"),
        ("off", "tree_tessellation_enabled vrs_enabled"),
        ("2", "directional_screen_space_shadow_quality vehicle_hd_count"),
        ("0", "decoration_resolution_shift"));

    /// What PS5 Pro wrote before its values went up: still PS5 Pro's own when leaving it.
    private static readonly Dictionary<string, string> EarlierProDetail = ProValues(
        ("high", "reflection_quality ped_max_texture_quality ped_prop_max_texture_quality"),
        ("medium", "volumetrics_quality texture_streaming_quality weapon_max_texture_quality"),
        ("on", "vrs_enabled"));

    private static Dictionary<string, string> ProValues(params (string Value, string Keys)[] groups) =>
        groups.SelectMany(group => group.Keys.Split(' ', StringSplitOptions.RemoveEmptyEntries)
                .Select(key => (key, group.Value)))
            .ToDictionary(pair => pair.key, pair => pair.Value, StringComparer.Ordinal);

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

        var target = new Dictionary<string, string>(ProDetail, StringComparer.Ordinal);
        if (VideoCard().Nvidia)
        {
            target["ray_reconstruction"] = "on";
            target["reflex"] = "boost";
        }
        if (RtxCard()) target["raw_reflections"] = "on";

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
                         EarlierProDetail.TryGetValue(row.Key, out var earlier) && row.Value == earlier))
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

    /// Whether the card can run Raw reflections. An unknown card counts as one that cannot.
    private static bool RtxCard() => VideoCard().Rtx;

    private static (bool Nvidia, bool Rtx, double MemoryGb)? videoCard;

    /// The largest graphics card Windows lists, and whether it is NVIDIA's.
    private static (bool Nvidia, bool Rtx, double MemoryGb) VideoCard()
    {
        if (videoCard is { } known) return known;
        (bool Nvidia, bool Rtx, double MemoryGb) best = (false, false, 0);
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
                        PicturePresets.IsRtx(description), gb);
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
