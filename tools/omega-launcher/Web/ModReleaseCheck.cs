using System.Net;
using System.Net.Http;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

// Release metadata only. The launcher owns the links, never a DLL or its sidecar.
// Adapted from upstream 7fe3a21e. Custom mods are never added to the installer queue.
internal sealed record ModSource(string Repository, string Version)
{
    internal static ModSource Parse(string repository, string version)
    {
        const string prefix = "https://github.com/";
        string project = repository.Trim().TrimEnd('/');
        if (project.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)) project = project[prefix.Length..];
        if (project.EndsWith(".git", StringComparison.OrdinalIgnoreCase)) project = project[..^4];
        if (project.Split('/') is not [var owner, var name] || !Valid(owner) || !Valid(name) ||
            name.EndsWith(".git", StringComparison.OrdinalIgnoreCase))
            throw new ArgumentException("Enter a GitHub project as owner/repository.");
        string installed = version.Trim();
        if (installed.Length > 255 || installed.Any(char.IsControl))
            throw new ArgumentException("Enter a version of at most 255 characters.");
        return new(project, installed);

        static bool Valid(string part) => part.Length is > 0 and <= 100 && part is not ("." or "..") &&
            part.All(c => char.IsAsciiLetterOrDigit(c) || c is '.' or '-' or '_');
    }

    internal string Status(string latest) => ModReleases.Compare(Version, latest) switch
    {
        < 0 => $"Update available ({latest})",
        0 => $"Up to date ({latest})",
        > 0 => $"Installed version is newer than {latest}",
        _ => $"Latest release {latest}",
    };
}

internal sealed record ModReleaseCheck(string? Tag, string? ETag = null, bool Restricted = false,
    DateTimeOffset? Checked = null)
{
    internal const string Legal = "Unavailable for legal reasons (HTTP 451).";

    /// How long an answer counts before the timer asks again. GitHub allows 60 API requests an hour
    /// for a whole connection, and the launcher checks several projects.
    internal static readonly TimeSpan Fresh = TimeSpan.FromHours(6);

    internal bool IsFresh(DateTimeOffset now) => Checked is { } at && at <= now && now - at < Fresh;

    /// The answers of earlier sessions, so opening the launcher again costs no requests.
    internal static Dictionary<string, ModReleaseCheck> Load(string file)
    {
        try
        {
            if (File.Exists(file) &&
                JsonSerializer.Deserialize<Dictionary<string, ModReleaseCheck?>>(File.ReadAllText(file)) is { } saved)
                return saved.Where(item => item.Value is not null).ToDictionary(item => item.Key, item => item.Value!);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) { }
        return [];
    }

    internal static void Save(string file, IReadOnlyDictionary<string, ModReleaseCheck> checks)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(file))!);
            File.WriteAllText(file, JsonSerializer.Serialize(checks));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    // A legal restriction supersedes a cached result and stops fallback requests.
    // Keep that restriction through transient failures until a successful response.
    internal static async Task<ModReleaseCheck> Read(HttpClient client, string project,
        string? managedId = null, ModReleaseCheck? cached = null)
    {
        string repo = ModSource.Parse(project, "").Repository;
        string endpoint = managedId is null ? "releases/latest" : "releases?per_page=30";
        try
        {
            using var request = new HttpRequestMessage(HttpMethod.Get, $"https://api.github.com/repos/{repo}/{endpoint}");
            request.Headers.UserAgent.ParseAdd("OmegaLauncher/1.0");
            if (cached is { ETag: not null, Tag: not null })
                request.Headers.TryAddWithoutValidation("If-None-Match", cached.ETag);
            using var response = await client.SendAsync(request);
            if ((int)response.StatusCode == 451) return new(null, Restricted: true, Checked: DateTimeOffset.UtcNow);
            if (response.StatusCode == HttpStatusCode.NotModified && cached?.Tag is not null)
                return cached with { Checked = DateTimeOffset.UtcNow };
            if (response.IsSuccessStatusCode)
            {
                string body = await response.Content.ReadAsStringAsync();
                string? tag = managedId is null ? StableTag(body) :
                    ModReleases.FromReleaseList(body, ModReleases.TagPattern(managedId), ModReleases.AllowsPrerelease(managedId));
                if (tag is not null) return new(tag, response.Headers.ETag?.ToString(), Checked: DateTimeOffset.UtcNow);
            }
            if (managedId is null) return new(null);
            using var feed = await client.GetAsync($"https://github.com/{repo}/releases.atom");
            if ((int)feed.StatusCode == 451) return new(null, Restricted: true, Checked: DateTimeOffset.UtcNow);
            if (feed.IsSuccessStatusCode &&
                ModReleases.FromAtomFeed(await feed.Content.ReadAsStringAsync(), ModReleases.TagPattern(managedId)) is { } fromFeed)
                return new(fromFeed, Checked: DateTimeOffset.UtcNow);
        }
        catch (Exception e) when (e is HttpRequestException or TaskCanceledException or JsonException or IOException or RegexMatchTimeoutException)
        {
        }
        return cached ?? new(null);
    }

    private static string? StableTag(string body)
    {
        using var doc = JsonDocument.Parse(body);
        var item = doc.RootElement;
        if (item.ValueKind != JsonValueKind.Object || !item.TryGetProperty("tag_name", out var tag) ||
            tag.ValueKind != JsonValueKind.String ||
            !item.TryGetProperty("draft", out var draft) || draft.ValueKind != JsonValueKind.False ||
            !item.TryGetProperty("prerelease", out var pre) || pre.ValueKind != JsonValueKind.False) return null;
        string version = tag.GetString()!.Trim();
        return version.Length is > 0 and <= 255 && !version.Any(char.IsControl) ? version : null;
    }
}
