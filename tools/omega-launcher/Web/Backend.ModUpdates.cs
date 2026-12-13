using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record ModPin(string Id, string Name, string Script, string Variable,
        Func<bool> Installed, Func<string?> InstalledVersion, Func<string, Task> Install);

    private sealed record ModUpdate(string Id, string Name, bool Installed, string? InstalledVersion,
        string Target, string? Upstream, bool Available);

    private static readonly HttpClient ModReleaseClient = new() { Timeout = TimeSpan.FromSeconds(6) };
    private static readonly Dictionary<string, string> ModReleaseRepos = new()
    {
        ["trainer"] = "modpapi/scripthook-vi",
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

    private bool ModInstallerBusy => trainerPending || kerosenePending || keroseneMultiPending ||
        meritlinePending || coopPending || viMpPending;

    private static Version? NumericRelease(string? version) =>
        Version.TryParse(version?.TrimStart('v', 'V').Split('-', 2)[0], out var number) ? number : null;

    private static bool NeedsModUpdate(string? installed, string available)
    {
        if (string.Equals(installed, available, StringComparison.OrdinalIgnoreCase)) return false;
        if (NumericRelease(installed) is not { } current || NumericRelease(available) is not { } target)
            return true;
        return target > current || (target == current && installed!.Contains('-') && !available.Contains('-'));
    }

    private async Task RefreshAndApplyModUpdatesAsync()
    {
        if (!PreviewMode || repo is null || checkingModUpdates || updatingMods ||
            launchPending || ModInstallerBusy || RunnerIsRunning()) return;
        try
        {
            await CheckModUpdates();
            if (modUpdates?.Any(mod => mod.Available) == true && !launchPending && !RunnerIsRunning())
                await ApplyModUpdates(null);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidOperationException)
        {
            System.Diagnostics.Debug.WriteLine("Automatic mod update: " + error.Message);
        }
    }

    private ModPin[] ModPins()
    {
        string? game = GamePath();
        string? folder = game is null ? null : Path.GetDirectoryName(game);
        ModPin[] pins =
        [
            new("trainer", "ScriptHook VI", "ScriptHookVI", "revision", () => TrainerInstalled(folder),
                () => folder is null ? null : ReadPinMarker(Path.Combine(folder, "shvi", "omega-version.txt")),
                version => UpdateTrainerAsync(version)),
            new("kerosene", "Kerosene", "Kerosene", "version", () => KeroseneInstalled,
                () => KeroseneVersion, version => ChangeKeroseneAsync(remove: false, releaseVersion: version)),
            new("keroseneMulti", "Kerosene Multiplayer", "KeroseneMulti", "version", () => KeroseneMultiInstalled,
                () => KeroseneMultiVersion, version => ChangeKeroseneMultiAsync(remove: false, releaseVersion: version)),
            new("meritline", "Meritline", "Meritline", "version", () => MeritlineInstalled,
                () => MeritlineVersion, version => ChangeMeritlineAsync(remove: false, releaseVersion: version)),
            new("coop", "4 Players Co-op", "4PlayersCoop", "version", () => CoopInstalled(folder),
                () => folder is null ? null : CoopVersion(folder), version => ChangeCoopAsync(remove: false, releaseVersion: version)),
            new("viMp", "VI-MP", "ViMp", "version", () => ViMpInstalled,
                () => ReadPinMarker(ViMpVersionFile), version => ChangeViMpAsync(remove: false, releaseVersion: version)),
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
        string? game = GamePath();
        bool coopProvidesCore = game is not null && CoopInstalled(Path.GetDirectoryName(game));
        foreach (ModPin pin in pins)
        {
            string? script = ReadPinMarker(Path.Combine(repo, "scripts", $"Install-{pin.Script}.ps1"));
            string target = Regex.Match(script ?? "", $@"(?m)^\${pin.Variable}\s*=\s*'([0-9A-Za-z.+-]+)'").Groups[1].Value;
            if (target.Length == 0) continue;
            bool installed = pin.Installed();
            string? version = installed ? pin.InstalledVersion() : null;
            string? upstream = upstreamModTags.GetValueOrDefault(pin.Id);
            string? supportedTag = pin.Id switch
            {
                "trainer" when !coopProvidesCore => @"^v0\.[0-9]+\.[0-9]+$",
                "kerosene" => @"^v0\.[0-9]+\.[0-9]+(?:-alpha)?$",
                "keroseneMulti" => @"^1\.[0-9]+\.[0-9]+$",
                "coop" or "meritline" => @"^v1\.[0-9]+\.[0-9]+$",
                "viMp" => @"^v0\.2\.[0-9]+$",
                _ => null,
            };
            if (PreviewMode && upstream is not null && supportedTag is not null &&
                Regex.IsMatch(upstream, supportedTag) && NeedsModUpdate(target, upstream))
                target = upstream;
            // A versioned trainer can be newer than the old commit-only fallback.
            bool keepStandaloneTrainer = pin.Id == "trainer" && NumericRelease(version) is not null &&
                NumericRelease(target) is null;
            updates.Add(new(pin.Id, pin.Name, installed, version, target, upstream,
                installed && !keepStandaloneTrainer && NeedsModUpdate(version, target)));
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
                ? "Mod updates are available." : "Checked mod versions." };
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
            bool includePrerelease = project == "iamdopamine/Meritline";
            string endpoint = includePrerelease ? "releases?per_page=5" : "releases/latest";
            using var request = new HttpRequestMessage(HttpMethod.Get, $"https://api.github.com/repos/{project}/{endpoint}");
            request.Headers.UserAgent.ParseAdd("OmegaLauncher/1.0");
            using var response = await ModReleaseClient.SendAsync(request);
            if (!response.IsSuccessStatusCode) return null;
            using var json = await JsonDocument.ParseAsync(await response.Content.ReadAsStreamAsync());
            if (includePrerelease)
                return json.RootElement.EnumerateArray().Select(release => release.GetProperty("tag_name").GetString())
                    .Where(tag => tag is not null && Regex.IsMatch(tag, @"^v1\.[0-9]+\.[0-9]+$"))
                    .OrderByDescending(NumericRelease).FirstOrDefault();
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
        if (updatingMods || checkingModUpdates || launchPending || RunnerIsRunning() || ModInstallerBusy)
            return new { toast = "Close the game and wait for any mod installer to finish." };
        ModPin[] pins = ModPins();
        ModUpdate[] wanted = ReadModUpdates(pins).Where(update => update.Available && (id is null || id == update.Id)).ToArray();
        if (wanted.Length == 0) return new { toast = "No mod updates are ready to install." };
        updatingMods = true;
        PushState();
        var failed = new List<string>();
        try
        {
            foreach (ModUpdate update in wanted)
            {
                ModPin pin = pins.Single(pin => pin.Id == update.Id);
                await pin.Install(update.Target);
                if (NeedsModUpdate(pin.InstalledVersion(), update.Target))
                    failed.Add(pin.Name);
            }
        }
        finally
        {
            updatingMods = false;
            modUpdates = ReadModUpdates(pins);
            PushState();
        }
        return new { toast = failed.Count == 0 ? "Mods updated." :
            "Could not update " + string.Join(", ", failed) + ". See each mod’s status." };
    }
}
