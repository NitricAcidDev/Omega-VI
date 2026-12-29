using OmegaLauncher.Web;

/// PS5 Pro is Series X and more: no row may be below what the game itself sets on Series X.
internal static class ProPresetTests
{
    private static readonly string[] Words = ["low", "medium", "high", "ultra", "max"];

    /// The game's own Series X values of the rows PS5 Pro writes, as its settings hold them.
    private static readonly Dictionary<string, int> SeriesX = new()
    {
        ["volumetrics_quality"] = 4, ["water_quality"] = 4,
        ["ped_max_texture_quality"] = 3, ["ped_prop_max_texture_quality"] = 3, ["vehicle_max_texture_quality"] = 3,
        ["alpha_transmission"] = 2, ["bvh_quality"] = 2, ["decal_quality"] = 2, ["deepsurface_quality"] = 2,
        ["directional_shadow_quality"] = 2, ["hair_gpu_memory_budget"] = 2, ["hair_simulation_quality"] = 2,
        ["local_shadow_quality"] = 2, ["mirror_quality"] = 2, ["shadow_soft_shadows"] = 2, ["tessellation"] = 2,
        ["texture_quality"] = 2, ["water_lighting_quality"] = 2, ["water_simulation_quality"] = 2,
        ["water_surface_wave_sim_quality"] = 2, ["vehicle_hd_count"] = 2,
        ["fur_display_quality"] = 1, ["global_illumination_quality"] = 1, ["lighting_quality"] = 1,
        ["particle_quality"] = 1, ["pom_quality"] = 1, ["shadow_alpha_shadow_quality"] = 1,
        ["shadow_grass_shadows"] = 1, ["subsurface_scatter_quality"] = 1, ["texture_streaming_quality"] = 1,
        ["timecycle_quality"] = 1, ["volumetrics_lighting_quality"] = 1, ["weapon_max_texture_quality"] = 1,
        ["async_compute_enabled"] = 1, ["damage_models_enabled"] = 1, ["rt_dynamic_shadows"] = 1,
        ["shadow_alpha_tinted_shadows"] = 1, ["shadow_particle_shadows"] = 1,
        ["decoration_resolution_shift"] = 0, ["directional_screen_space_shadow_quality"] = 0, ["map_msaa"] = 0,
        ["reflection_quality"] = 0, ["rt_directional_shadows"] = 0, ["rt_lod_light_shadows"] = 0,
        ["shadow_long_shadows"] = 0, ["tree_tessellation_enabled"] = 0,
        ["volumetrics_raymarch_resolution_unclamped"] = 0, ["vrs_enabled"] = 0,
    };

    public static void Run(Action<bool, string> check)
    {
        foreach (var (key, value) in ProPreset.Detail)
        {
            // The runner's own row, not one of the game's settings.
            if (key == "full_reflections") continue;
            bool known = SeriesX.TryGetValue(key, out int console);
            check(known, $"PS5 Pro row {key} has a Series X value to compare with");
            if (!known || value.Length == 0) continue;
            int word = Array.IndexOf(Words, value);
            int level = word >= 0 ? word : value == "on" ? 1 : value == "off" ? 0 : int.Parse(value);
            // More is lower only for the shift.
            check(key == "decoration_resolution_shift" ? level <= console : level >= console,
                $"PS5 Pro {key} = {value} is not below Series X");
        }
        check(ProPreset.Detail["volumetrics_quality"] == "" && ProPreset.Detail["water_quality"] == "",
            "PS5 Pro leaves the game's own volumetrics and water quality");
        check(ProPreset.Earlier.Contains(("volumetrics_quality", "high")) &&
              ProPreset.Earlier.Contains(("volumetrics_quality", "medium")) &&
              ProPreset.Earlier.Contains(("water_quality", "high")),
            "What earlier launchers wrote is taken back on leaving PS5 Pro");
    }
}
