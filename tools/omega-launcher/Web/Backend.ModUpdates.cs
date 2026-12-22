using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record ModPin(string Id, string Name, (string Script, string Variable)? Pin,
        Func<bool> Installed, Func<string?> InstalledVersion, Func<string, Task> Install);

    private sealed record ModUpdate(string Id, string Name, bool Installed, string? InstalledVersion,
        string? Target, string? Upstream, bool Available);

    private static readonly HttpClient ModReleaseClient = new() { Timeout = TimeSpan.FromSeconds(6) };
    private static readonly Dictionary<string, string> ModReleaseRepos = new()
    {
        ["kerosene"] = "ACDevkit/Kerosene",
        ["meritline"] = "iamdopamine/Meritline",
        ["viMp"] = "VI-MP/VI-MP",
        ["revivedMp"] = "ReVIvedMP/ReVIved-MP",
        ["sixM"] = "PlaySixM/launcher",
        ["vise"] = "letilav0/VISE",
    };
    private Dictionary<string, string?> upstreamModTags = new();
    private ModUpdate[]? modUpdates;
    private bool checkingModUpdates;
    private bool updatingMods;

    private bool ModInstallerBusy => kerosenePending || keroseneMultiPending ||
        meritlinePending || visePending || viMpPending || revivedMpPending || sixMPending;

    private static Version? NumericRelease(string? version) =>
        Version.TryParse(version?.TrimStart('v', 'V').Split('-', 2)[0], out var number) ? number : null;

    private static bool NeedsModUpdate(string? installed, string available) =>
        ModReleases.NeedsUpdate(installed, available);

    private async Task RefreshAndApplyModUpdatesAsync()
    {
        if (!PreviewMode || checkingModUpdates || updatingMods ||
            launchPending || ModInstallerBusy || RunnerIsRunning()) return;
        try
        {
            await CheckModUpdates();
            if (modUpdates?.Any(mod => mod.Available) == true && !launchPending && !RunnerIsRunning())
                await ApplyModUpdates(null, automatic: true);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidOperationException)
        {
            System.Diagnostics.Debug.WriteLine("Automatic mod update: " + error.Message);
        }
    }

    // Releases that did not install, one "id version" per line. The automatic update tries each only
    // once, so a download antivirus blocks is not fetched again every few minutes. Update still does.
    private static string FailedModUpdatesFile => Path.Combine(PreviewRoot, "mod-updates-failed.txt");

    private static HashSet<string> ReadFailedModUpdates()
    {
        try { return File.Exists(FailedModUpdatesFile) ? [.. File.ReadAllLines(FailedModUpdatesFile)] : []; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return []; }
    }

    private ModPin[] ModPins()
    {
        ModPin[] pins =
        [
            new("kerosene", "Kerosene", ("Kerosene", "version"), () => KeroseneInstalled,
                () => KeroseneVersion, version => ChangeKeroseneAsync(remove: false, releaseVersion: version)),
            new("meritline", "Meritline", ("Meritline", "version"), () => MeritlineInstalled,
                () => MeritlineVersion, version => ChangeMeritlineAsync(remove: false, releaseVersion: version)),
            new("vise", "VISE", ("VISE", "version"), () => ViseInstalled,
                () => ReadPinMarker(ViseVersionFile), version => ChangeViseAsync(remove: false, releaseVersion: version)),
            new("viMp", "VI-MP", ("ViMp", "version"), () => ViMpInstalled,
                () => ReadPinMarker(ViMpVersionFile), version => ChangeViMpAsync(remove: false, releaseVersion: version)),
            new("revivedMp", "ReVIvedMP", ("ReVivedMP", "version"), () => RevivedMpInstalled,
                () => ReadPinMarker(RevivedMpVersionFile), version => ChangeRevivedMpAsync(remove: false, releaseVersion: version)),
            new("sixM", "SixM", null, () => SixMExecutable() is not null, SixMVersion, version => InstallSixMAsync(version)),
        ];
        return pins.Where(pin => PreviewMode || pin.Id is not ("viMp" or "sixM" or "vise")).ToArray();
    }

    /// The release each install script starts from, read once from the scripts inside the launcher.
    private static readonly Dictionary<string, string> ScriptPins = new();

    private static string ScriptPin((string Script, string Variable) source)
    {
        if (ScriptPins.TryGetValue(source.Script, out var known)) return known;
        string script = ModScripts.Read(typeof(Backend).Assembly, $"Install-{source.Script}.ps1") ?? "";
        return ScriptPins[source.Script] =
            Regex.Match(script, $@"(?m)^\${source.Variable}\s*=\s*'([0-9A-Za-z.+-]+)'").Groups[1].Value;
    }

    private static string? ReadPinMarker(string path)
    {
        try { return File.Exists(path) ? File.ReadAllText(path).Trim() : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    private ModUpdate[] ReadModUpdates(ModPin[] pins)
    {
        var updates = new List<ModUpdate>();
        foreach (ModPin pin in pins)
        {
            string? target = null;
            if (pin.Pin is { } source)
            {
                target = ScriptPin(source);
                if (target.Length == 0) continue;
            }
            bool installed = pin.Installed();
            string? version = installed ? pin.InstalledVersion() : null;
            string? upstream = upstreamModTags.GetValueOrDefault(pin.Id);
            string? supportedTag = ModReleases.TagPattern(pin.Id);
            if (PreviewMode && upstream is not null && supportedTag is not null &&
                Regex.IsMatch(upstream, supportedTag) && (target is null || NeedsModUpdate(target, upstream)))
                target = upstream;
            updates.Add(new(pin.Id, pin.Name, installed, version, target, upstream,
                installed && target is not null && (pin.Pin is null
                    ? ModReleases.Compare(target, version) is > 0
                    : NeedsModUpdate(version, target))));
        }
        return [.. updates];
    }

    private async Task<object> CheckModUpdates()
    {
        if (!PreviewMode && repo is null) return new { toast = "The Omega checkout is unavailable." };
        if (checkingModUpdates || updatingMods) return new { toast = "A mod check or update is already running." };
        ModPin[] pins = ModPins();
        modUpdates = ReadModUpdates(pins);
        checkingModUpdates = true;
        PushState();
        try
        {
            var tags = await Task.WhenAll(pins.Where(pin => ModReleaseRepos.ContainsKey(pin.Id))
                .Select(async pin => (pin.Id, Tag: await ReadModReleaseAsync(pin.Id, ModReleaseRepos[pin.Id]))));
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

    // ETag and last good answer per repository: a 304 does not count against GitHub's 60 requests
    // an hour per address, and a failed check keeps the last known release instead of forgetting it.
    private static readonly Dictionary<string, (string? ETag, string? Tag)> ModReleaseCache = new();

    private static async Task<string?> ReadModReleaseAsync(string id, string project)
    {
        string pattern = ModReleases.TagPattern(id);
        ModReleaseCache.TryGetValue(project, out var cached);
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get,
                $"https://api.github.com/repos/{project}/releases?per_page=30");
            request.Headers.UserAgent.ParseAdd("OmegaLauncher/1.0");
            if (cached.ETag is not null && cached.Tag is not null)
                request.Headers.TryAddWithoutValidation("If-None-Match", cached.ETag);
            using var response = await ModReleaseClient.SendAsync(request);
            if (response.StatusCode == System.Net.HttpStatusCode.NotModified && cached.Tag is not null)
                return cached.Tag;
            if (response.IsSuccessStatusCode)
            {
                string? tag = ModReleases.FromReleaseList(await response.Content.ReadAsStringAsync(),
                    pattern, ModReleases.AllowsPrerelease(id));
                if (tag is not null)
                {
                    ModReleaseCache[project] = (response.Headers.ETag?.ToString(), tag);
                    return tag;
                }
            }
            // Rate limited, renamed or otherwise refused: the public feed lists the same tags.
            using var feed = await ModReleaseClient.GetAsync($"https://github.com/{project}/releases.atom");
            if (feed.IsSuccessStatusCode &&
                ModReleases.FromAtomFeed(await feed.Content.ReadAsStringAsync(), pattern) is { } fromFeed)
            {
                ModReleaseCache[project] = (null, fromFeed);
                return fromFeed;
            }
        }
        catch (Exception e) when (e is HttpRequestException or TaskCanceledException or JsonException or IOException or RegexMatchTimeoutException)
        {
        }
        return cached.Tag;
    }

    private async Task<object?> ApplyModUpdates(string? id, bool automatic = false)
    {
        if (updatingMods || checkingModUpdates || launchPending || RunnerIsRunning() || ModInstallerBusy)
            return new { toast = "Close the game and wait for any mod installer to finish." };
        ModPin[] pins = ModPins();
        HashSet<string> failedBefore = ReadFailedModUpdates();
        ModUpdate[] wanted = ReadModUpdates(pins).Where(update => update.Available && (id is null || id == update.Id) &&
            !(automatic && failedBefore.Contains($"{update.Id} {update.Target}"))).ToArray();
        if (wanted.Length == 0) return new { toast = "No mod updates are ready to install." };
        updatingMods = true;
        PushState();
        var failed = new List<string>();
        try
        {
            foreach (ModUpdate update in wanted)
            {
                ModPin pin = pins.Single(pin => pin.Id == update.Id);
                string target = update.Target!; // Only rows with an update target can be applied.
                await pin.Install(target);
                if (NeedsModUpdate(pin.InstalledVersion(), target))
                {
                    failed.Add(pin.Name);
                    if (failedBefore.Add($"{update.Id} {target}"))
                        try { File.WriteAllLines(FailedModUpdatesFile, failedBefore); }
                        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
                }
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
