using System.Text.Json.Nodes;

namespace OmegaLauncher.Web;

internal static class SixMProfile
{
    private const string OmegaName = "Omega Runner NG";

    internal static bool Configure(JsonObject config, string? gameDirectory, string? hostDirectory,
        bool disableStartup, out bool usesOmegaHost)
    {
        usesOmegaHost = false;
        if (config["schema"]?.GetValue<int>() != 1) return false;
        bool changed = false;
        if (disableStartup)
        {
            if (config["settings"] is not JsonObject settings)
            {
                settings = new JsonObject();
                config["settings"] = settings;
            }
            if (settings["start_with_windows"]?.GetValue<bool>() != false)
            {
                settings["start_with_windows"] = false;
                changed = true;
            }
        }
        if (gameDirectory is null || hostDirectory is null) return changed;

        if (config["installs"] is not JsonArray installs)
        {
            installs = new JsonArray();
            config["installs"] = installs;
        }
        var profiles = installs.OfType<JsonObject>().ToArray();
        string? activeId = config["active_install"]?.GetValue<string>();
        var active = profiles.FirstOrDefault(profile => profile["id"]?.GetValue<string>() == activeId);
        var omega = profiles.FirstOrDefault(profile => (profile["host"]?.GetValue<string>() is "custom" or "vodka") &&
            profile["custom_name"]?.GetValue<string>() == OmegaName && profile["name"]?.GetValue<string>() == OmegaName);
        bool chooseOmega = active is null || active == omega ||
            (string.IsNullOrEmpty(active["host_dir"]?.GetValue<string>()) &&
             string.IsNullOrEmpty(active["game_dir"]?.GetValue<string>()));
        if (omega is null)
        {
            int next = Math.Max(1, config["next_install"]?.GetValue<int>() ?? 1);
            while (profiles.Any(profile => profile["id"]?.GetValue<string>() == $"install-{next}"))
                next++;
            omega = new JsonObject
            {
                ["id"] = $"install-{next}",
                ["name"] = OmegaName,
                ["host"] = "vodka",
                ["custom_name"] = OmegaName,
                ["source_dir"] = "",
                ["graphics_preset"] = "",
                ["graphics_overrides"] = new JsonObject(),
                ["graphics_pending"] = true,
                ["last_launch"] = 0,
                ["created"] = DateTimeOffset.UtcNow.ToUnixTimeMilliseconds(),
                ["gpu"] = "auto",
                ["gpu_exe"] = "",
                ["rdna"] = false,
            };
            installs.Add(omega);
            config["next_install"] = next + 1;
            changed = true;
        }
        string? currentHost = omega["host_dir"]?.GetValue<string>();
        if (omega["host"]?.GetValue<string>() != "vodka" ||
            omega["game_dir"]?.GetValue<string>() != gameDirectory ||
            (!string.Equals(currentHost, hostDirectory, StringComparison.OrdinalIgnoreCase) &&
             !IsPreparedFrom(currentHost, hostDirectory)))
        {
            omega["host"] = "vodka";
            omega["game_dir"] = gameDirectory;
            omega["host_dir"] = hostDirectory;
            changed = true;
        }
        if (chooseOmega && active != omega)
        {
            config["active_install"] = omega["id"]?.GetValue<string>();
            changed = true;
        }
        usesOmegaHost = chooseOmega;
        return changed;
    }

    private static bool IsPreparedFrom(string? host, string source)
    {
        if (string.IsNullOrEmpty(host) || !Path.IsPathFullyQualified(host) ||
            Path.GetDirectoryName(Path.TrimEndingDirectorySeparator(host)) is not { } root)
            return false;
        string marker = Path.Combine(root, "sixm-host-profile.json");
        if (!File.Exists(marker)) return false;
        try
        {
            var profile = JsonNode.Parse(File.ReadAllText(marker));
            return profile?["host"]?.GetValue<string>() == "vodka" &&
                string.Equals(profile["save_host"]?.GetValue<string>(), source, StringComparison.OrdinalIgnoreCase);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Text.Json.JsonException or InvalidOperationException)
        {
            return false;
        }
    }

    internal static bool Prepare(string configPath, string? gameDirectory, string? hostDirectory, bool disableStartup)
    {
        string? original = File.Exists(configPath) ? File.ReadAllText(configPath) : null;
        var config = original is null
            ? new JsonObject { ["schema"] = 1 }
            : JsonNode.Parse(original) as JsonObject ?? throw new InvalidDataException("SixM launcher settings are invalid.");
        if (!Configure(config, gameDirectory, hostDirectory, disableStartup, out bool usesOmegaHost))
            return usesOmegaHost;

        string directory = Path.GetDirectoryName(configPath)!;
        Directory.CreateDirectory(directory);
        string pending = Path.Combine(directory, $".omega-sixm-{Guid.NewGuid():N}.tmp");
        try
        {
            File.WriteAllText(pending, config.ToJsonString());
            if (original is null)
                File.Move(pending, configPath);
            else
            {
                if (File.ReadAllText(configPath) != original)
                    throw new IOException("SixM settings changed. Exit SixM and try again.");
                File.Move(pending, configPath, overwrite: true);
            }
        }
        finally { File.Delete(pending); }
        return usesOmegaHost;
    }
}
