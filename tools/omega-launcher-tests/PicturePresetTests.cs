using OmegaLauncher.Web;

/// Raw reflections and Omega's tuning in the built-in presets.
internal static class PicturePresetTests
{
    public static void Run(Action<bool, string> check)
    {
        var maxFps = PicturePresets.Find("max-fps")!;
        var balanced = PicturePresets.Find("balanced")!;
        var quality = PicturePresets.Find(PicturePresets.QualityId)!;
        check(PicturePresets.All.Where(preset => !preset.Raw).SequenceEqual([maxFps]),
            "every built-in preset but Max FPS has Raw reflections");

        foreach (var preset in PicturePresets.All)
        {
            var rtx = PicturePresets.Graphics(preset, rtx: true);
            string wanted = preset.Raw ? "on" : "off";
            check(rtx["raw_reflections"] == wanted && rtx["ray_reconstruction"] == wanted && rtx["upscaler"] == "",
                $"{preset.Name} sets Raw reflections together with the Ray Reconstruction and upscaler they need");
            var tuning = PicturePresets.Reflections(preset, null, rtx: true).Tuning;
            check(PicturePresets.Tuning.All(row => tuning[row.Key] == (preset.Raw ? row.On : row.Off)),
                $"{preset.Name} sets the whole tuning on an RTX card");
            check(!PicturePresets.Graphics(preset, rtx: false).ContainsKey("raw_reflections"),
                $"{preset.Name} leaves Raw reflections alone on a card that cannot run them");
            var amd = PicturePresets.Graphics(preset, rtx: false, rayRegen: true);
            check(amd["ray_regeneration"] == wanted && !amd.ContainsKey("ray_reconstruction") && !amd.ContainsKey("raw_reflections"),
                $"{preset.Name} sets Ray Regeneration on an RX 9000 card and leaves NVIDIA rows alone");
        }

        // Cards without Ray Reconstruction keep what the presets did before.
        var plain = PicturePresets.Reflections(balanced, "performance", rtx: false);
        check(plain.Graphics.Count == 0 && plain.Tuning.Count == 0, "other cards: Balanced leaves reflections alone");
        check(PicturePresets.Reflections(quality, null, rtx: false) is { } on && on.Graphics["ray_reconstruction"] == "on" &&
              on.Tuning.Count == PicturePresets.FilterTuning.Length && on.Tuning["OMEGA_ENV_OMEGA_RT_DENOISE"] == "1",
            "other cards: Quality sets the filter tuning");
        check(PicturePresets.Reflections(balanced, PicturePresets.QualityId, rtx: false) is { } off &&
              off.Graphics["ray_reconstruction"] == "off" && off.Tuning["OMEGA_ENV_OMEGA_RT_DENOISE"] == "0",
            "other cards: the preset after Quality puts the filter tuning back");

        // The player's own choices come back after a preset set Raw reflections.
        Dictionary<string, string> mine = new() { ["raw_reflections"] = "off", ["ray_reconstruction"] = "" };
        var applied = PicturePresets.Graphics(balanced, rtx: true);
        var mix = QualityRestore.Capture(null, mine, applied);
        var restored = mix.Restore(mine.Keys.ToDictionary(key => key, key => applied[key]));
        check(restored["raw_reflections"] == "off" && restored["ray_reconstruction"] == "",
            "Restore custom settings brings back Raw reflections as the player had them");

        check(PicturePresets.IsRtx("NVIDIA GeForce RTX 5060 Ti") && PicturePresets.IsRtx("NVIDIA RTX A4000") &&
              !PicturePresets.IsRtx("NVIDIA GeForce GTX 1660") && !PicturePresets.IsRtx("AMD Radeon RX 9070 XT") &&
              !PicturePresets.IsRtx(null), "only RTX cards count as able to run Raw reflections");
        check(PicturePresets.IsRayRegen("AMD Radeon RX 9070 XT") && PicturePresets.IsRayRegen("Radeon RX 9060") &&
              !PicturePresets.IsRayRegen("AMD Radeon RX 7900 XTX") && !PicturePresets.IsRayRegen("NVIDIA GeForce RTX 5060 Ti") &&
              !PicturePresets.IsRayRegen(null), "only Radeon RX 9000 cards count as able to run Ray Regeneration");
        check(PicturePresets.Graphics(balanced, rtx: true)["ray_reconstruction"] == "on" &&
              !PicturePresets.Graphics(balanced, rtx: true).ContainsKey("ray_regeneration"),
            "an RTX card still starts Balanced with Ray Reconstruction");
    }
}
