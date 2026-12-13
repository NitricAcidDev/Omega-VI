using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record ModPin(string Id, string Name, string Script, string Variable,
        Func<bool> Installed, Func<string?> InstalledVersion, Func<Task> Install);

    private sealed record ModUpdate(string Id, string Name, bool Installed, string? InstalledVersion,
        string Target, string? Upstream, bool Available);

    private static readonly HttpClient ModReleaseClient = new() { Timeout = TimeSpan.FromSeconds(6) };
    private static readonly Dictionary<string, string> ModReleaseRepos = new()
    {
        ["kerosene"] = "ACDevkit/Kerosene",
        ["keroseneMulti"] = "Satanas1275/Kerosene-multiplayer",
        ["meritline"] = "iamdopamine/Meritline",
        ["coop"] = "vyksav/4PlayersCoop",
        ["viMp"] = "bcortezf/VI-MP",
    };
    private Dictionary<string, string?> upstreamModTags = new();
    private ModUpdate[]? modUpdates;
    private bool checkingModUpdates;
    private bool updatingMods;

    private ModPin[] ModPins()
    {
        string? game = GamePath();
        string? folder = game is null ? null : Path.GetDirectoryName(game);
        ModPin[] pins =
        [
            new("trainer", "ScriptHook VI", "ScriptHookVI", "revision", () => TrainerInstalled(folder),
                () => folder is null ? null : ReadPinMarker(Path.Combine(folder, "shvi", "omega-version.txt")),
                UpdateTrainerAsync),
            new("kerosene", "Kerosene", "Kerosene", "version", () => KeroseneInstalled,
                () => KeroseneVersion, () => ChangeKeroseneAsync(remove: false)),
            new("keroseneMulti", "Kerosene Multiplayer", "KeroseneMulti", "version", () => KeroseneMultiInstalled,
                () => KeroseneMultiVersion, () => ChangeKeroseneMultiAsync(remove: false)),
            new("meritline", "Meritline", "Meritline", "version", () => MeritlineInstalled,
                () => MeritlineVersion, () => ChangeMeritlineAsync(remove: false)),
            new("coop", "4 Players Co-op", "4PlayersCoop", "version", () => CoopInstalled(folder),
                () => folder is null ? null : CoopVersion(folder), () => ChangeCoopAsync(remove: false)),
            new("viMp", "VI-MP", "ViMp", "version", () => ViMpInstalled,
                () => ReadPinMarker(ViMpVersionFile), () => ChangeViMpAsync(remove: false)),
        ];
        return PreviewMode ? pins : pins.Where(pin => pin.Id != "viMp").ToArray();
    }

    private static string? ReadPinMarker(string path)
    {
        try { return File.Exists(path) ? File.ReadAllText(path).Trim() : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    private ModUpdate[] ReadModUpdates(ModPin[] pins)
    {
        if (repo is null) return [];
        var updates = new List<ModUpdate>();
        foreach (ModPin pin in pins)
        {
            string? script = ReadPinMarker(Path.Combine(repo, "scripts", $"Install-{pin.Script}.ps1"));
            string target = Regex.Match(script ?? "", $@"(?m)^\${pin.Variable}\s*=\s*'([0-9A-Za-z.+-]+)'").Groups[1].Value;
            if (target.Length == 0) continue;
            bool installed = pin.Installed();
            string? version = installed ? pin.InstalledVersion() : null;
            updates.Add(new(pin.Id, pin.Name, installed, version, target, upstreamModTags.GetValueOrDefault(pin.Id),
                installed && !string.Equals(target, version, StringComparison.OrdinalIgnoreCase)));
        }
        return [.. updates];
    }

    private async Task<object> CheckModUpdates()
    {
        if (repo is null) return new { toast = "The Omega checkout is unavailable." };
        if (checkingModUpdates || updatingMods) return new { toast = "A mod check or update is already running." };
        ModPin[] pins = ModPins();
        modUpdates = ReadModUpdates(pins);
        checkingModUpdates = true;
        PushState();
        try
        {
            var tags = await Task.WhenAll(pins.Where(pin => ModReleaseRepos.ContainsKey(pin.Id))
                .Select(async pin => (pin.Id, Tag: await ReadModReleaseAsync(ModReleaseRepos[pin.Id]))));
            upstreamModTags = tags.ToDictionary(item => item.Id, item => item.Tag);
            modUpdates = ReadModUpdates(ModPins());
            return new { toast = modUpdates.Any(update => update.Available)
                ? "Pinned mod updates are available." : "Checked Omega’s pins and upstream releases." };
        }
        finally
        {
            checkingModUpdates = false;
            PushState();
        }
    }

    private static async Task<string?> ReadModReleaseAsync(string project)
    {
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, $"https://api.github.com/repos/{project}/releases/latest");
            request.Headers.UserAgent.ParseAdd("OmegaLauncher/1.0");
            using var response = await ModReleaseClient.SendAsync(request);
            if (!response.IsSuccessStatusCode) return null;
            using var json = await JsonDocument.ParseAsync(await response.Content.ReadAsStreamAsync());
            return json.RootElement.TryGetProperty("tag_name", out var tag) && tag.ValueKind == JsonValueKind.String
                ? tag.GetString() : null;
        }
        catch (Exception e) when (e is HttpRequestException or TaskCanceledException or JsonException or IOException)
        {
            return null;
        }
    }

    private async Task<object?> ApplyModUpdates(string? id)
    {
        if (updatingMods || checkingModUpdates || launchPending || RunnerIsRunning() || trainerPending || kerosenePending ||
            keroseneMultiPending || meritlinePending || coopPending || viMpPending)
            return new { toast = "Close the game and wait for any mod installer to finish." };
        ModPin[] pins = ModPins();
        ModUpdate[] wanted = ReadModUpdates(pins).Where(update => update.Available && (id is null || id == update.Id)).ToArray();
        if (wanted.Length == 0) return new { toast = "There are no pending pinned updates." };
        updatingMods = true;
        PushState();
        var failed = new List<string>();
        try
        {
            foreach (ModUpdate update in wanted)
            {
                ModPin pin = pins.Single(pin => pin.Id == update.Id);
                await pin.Install();
                if (!string.Equals(pin.InstalledVersion(), update.Target, StringComparison.OrdinalIgnoreCase))
                    failed.Add(pin.Name);
            }
        }
        finally
        {
            updatingMods = false;
            modUpdates = ReadModUpdates(pins);
            PushState();
        }
        return new { toast = failed.Count == 0 ? "Mods updated to Omega’s pinned versions." :
            "Could not apply the pinned update for " + string.Join(", ", failed) + ". See each mod’s status." };
    }
}
