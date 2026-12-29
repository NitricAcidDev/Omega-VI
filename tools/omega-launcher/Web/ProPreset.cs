namespace OmegaLauncher.Web;

/// The graphics settings PS5 Pro writes (Backend.ProMode.cs). The values were adapted from
/// recompdev/tequila v0.3.0 (GPL-3.0) and LMB v0.6.3.
internal static class ProPreset
{
    /// An empty value leaves the game's own. The game holds volumetrics_quality and water_quality at 4,
    /// above "ultra", so any word below "max" would lower them.
    internal static readonly Dictionary<string, string> Detail = Values(
        ("", "volumetrics_quality water_quality"),
        ("ultra", "bvh_quality vehicle_max_texture_quality reflection_quality ped_max_texture_quality " +
            "ped_prop_max_texture_quality"),
        ("high", "global_illumination_quality mirror_quality directional_shadow_quality " +
            "local_shadow_quality shadow_soft_shadows lighting_quality particle_quality subsurface_scatter_quality " +
            "tessellation texture_quality decal_quality deepsurface_quality fur_display_quality " +
            "hair_gpu_memory_budget hair_simulation_quality texture_streaming_quality weapon_max_texture_quality " +
            "pom_quality shadow_alpha_shadow_quality shadow_grass_shadows water_lighting_quality " +
            "water_simulation_quality water_surface_wave_sim_quality"),
        ("medium", "volumetrics_lighting_quality timecycle_quality"),
        ("low", "rt_directional_shadows"),
        ("on", "rt_lod_light_shadows rt_dynamic_shadows async_compute_enabled damage_models_enabled " +
            "shadow_alpha_tinted_shadows shadow_long_shadows shadow_particle_shadows " +
            "volumetrics_raymarch_resolution_unclamped map_msaa full_reflections"),
        ("off", "tree_tessellation_enabled vrs_enabled"),
        ("2", "directional_screen_space_shadow_quality vehicle_hd_count"),
        ("0", "decoration_resolution_shift"))
        .ToDictionary(row => row.Key, row => row.Value, StringComparer.Ordinal);

    /// What PS5 Pro wrote in earlier launchers: still its own when leaving it.
    internal static readonly HashSet<(string Key, string Value)> Earlier = Values(
        ("high", "reflection_quality ped_max_texture_quality ped_prop_max_texture_quality " +
            "volumetrics_quality water_quality"),
        ("medium", "volumetrics_quality texture_streaming_quality weapon_max_texture_quality"),
        ("on", "vrs_enabled")).ToHashSet();

    private static IEnumerable<(string Key, string Value)> Values(params (string Value, string Keys)[] groups) =>
        groups.SelectMany(group => group.Keys.Split(' ', StringSplitOptions.RemoveEmptyEntries)
            .Select(key => (key, group.Value)));
}
