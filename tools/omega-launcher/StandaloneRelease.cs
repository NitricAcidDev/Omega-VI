using System.IO.Compression;
using System.Net;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher;

internal static class StandaloneRelease
{
    internal const string Repository = "NitricAcidDev/Omega-VI";
    internal const string RunnerAsset = "Omega-Runner-NG.zip";
    internal const string LauncherAsset = "Omega.Launcher.exe";
    internal const string BundleAsset = "Omega-Launcher+Runner.zip";
    // The bundle's names before: up to v1.6.0, then up to v4.2.0.
    private const string OldBundleAsset = "Omega-VI-Windows-x64.zip";
    private const string UnprefixedBundleAsset = "Launcher+Runner.zip";
    private const long Limit = 256L * 1024 * 1024;

    internal sealed record Asset(Uri Url, long? Size, string Digest);
    internal sealed record Release(string Tag, Asset? Runner, Asset? Launcher, Asset? Bundle, int? Build = null);

    internal static bool ValidTag(string? tag) =>
        tag is not null && Regex.IsMatch(tag, @"\Av[0-9]{1,8}(?:\.[0-9]{1,8}){0,2}\z");

    internal static bool ValidCommit(string? commit) =>
        commit is not null && Regex.IsMatch(commit, @"\A[0-9a-f]{40}\z");

    internal static bool IsNightlyTag(string tag) =>
        tag.StartsWith("nightly-", StringComparison.Ordinal) && ValidCommit(tag[8..]);

    internal static Release Read(JsonElement release, string? nightlyTag = null)
    {
        string tag = release.GetProperty("tag_name").GetString() ?? "";
        bool matches = nightlyTag is null ? ValidTag(tag)
            : tag == nightlyTag && IsNightlyTag(tag) && release.GetProperty("target_commitish").GetString() == tag[8..];
        if (!matches || release.GetProperty("draft").GetBoolean() ||
            release.GetProperty("prerelease").GetBoolean() != (nightlyTag is not null))
            throw new InvalidDataException("GitHub did not return the requested published release.");

        var assets = new Dictionary<string, Asset>(StringComparer.Ordinal);
        foreach (var entry in release.GetProperty("assets").EnumerateArray())
        {
            string? name = entry.GetProperty("name").GetString();
            if (name is not (RunnerAsset or LauncherAsset or BundleAsset or OldBundleAsset or UnprefixedBundleAsset or "Omega Launcher.exe" or "Omega-VI-Launcher.exe"))
                continue;
            string? digest = entry.TryGetProperty("digest", out var value) ? value.GetString() : null;
            if (digest is null || !Regex.IsMatch(digest, @"\Asha256:[0-9a-fA-F]{64}\z")) continue;
            string trusted = $"https://github.com/{Repository}/releases/download/{tag}/{Uri.EscapeDataString(name)}";
            long size = entry.GetProperty("size").GetInt64();
            if (size <= 0 || size > Limit || entry.GetProperty("browser_download_url").GetString() != trusted ||
                !assets.TryAdd(name, new(new Uri(trusted), size, digest[7..])))
                throw new InvalidDataException($"GitHub returned an invalid release asset: {name}.");
        }
        return new(tag, assets.GetValueOrDefault(RunnerAsset), assets.GetValueOrDefault(LauncherAsset) ??
            assets.GetValueOrDefault("Omega Launcher.exe") ?? assets.GetValueOrDefault("Omega-VI-Launcher.exe"),
            assets.GetValueOrDefault(BundleAsset) ??
            assets.GetValueOrDefault(UnprefixedBundleAsset) ?? assets.GetValueOrDefault(OldBundleAsset),
            nightlyTag is null ? null : NightlyBuild(release));
    }

    // The workflow titles a Nightly "Nightly v1035 (63a1419) · date".
    private static int? NightlyBuild(JsonElement release) =>
        release.TryGetProperty("name", out var name) && name.ValueKind == JsonValueKind.String &&
        Regex.Match(name.GetString()!, @"\ANightly v([0-9]{1,8}) ") is { Success: true } match
            ? int.Parse(match.Groups[1].Value, System.Globalization.CultureInfo.InvariantCulture) : null;

    /// "Nightly v1035 (63a1419)", or the commit alone where the release does not say its number.
    internal static string NightlyLabel(string commit, int? build) =>
        build is { } number ? $"Nightly v{number} ({commit[..7]})" : $"Nightly {commit[..7]}";

    internal static async Task<Release> FindAsync(HttpClient client, string tag, CancellationToken cancel) =>
        await FindPublishedAsync(client, tag, cancel) ?? throw new InvalidDataException("The requested release is unavailable.");

    internal static async Task<Release?> FindNightlyAsync(HttpClient client, string commit, CancellationToken cancel)
    {
        if (!ValidCommit(commit)) throw new InvalidDataException("Invalid Main commit.");
        var release = await FindPublishedAsync(client, "nightly-" + commit, cancel);
        return release is { Runner: not null, Launcher: not null } ? release : null;
    }

    private static Release? nightlySeen;

    /// The update check's look for a commit's Nightly. It runs every five minutes, so it reads the
    /// release page, which has no hourly limit, and asks the API once, for the build number.
    internal static async Task<Release?> CheckNightlyAsync(HttpClient client, string commit, CancellationToken cancel)
    {
        if (!ValidCommit(commit)) throw new InvalidDataException("Invalid Main commit.");
        string tag = "nightly-" + commit;
        if (nightlySeen?.Tag == tag) return nightlySeen;
        if (await FindOnWebAsync(client, tag, cancel) is not { Runner: not null, Launcher: not null }) return null;
        return nightlySeen = await FindNightlyAsync(client, commit, cancel);
    }

    private static async Task<Release?> FindPublishedAsync(HttpClient client, string tag, CancellationToken cancel)
    {
        bool nightly = IsNightlyTag(tag);
        if (tag != "latest" && !ValidTag(tag) && !nightly) throw new InvalidDataException("Invalid release tag.");
        string path = tag == "latest" ? "latest" : $"tags/{tag}";
        using var request = new HttpRequestMessage(HttpMethod.Get, $"https://api.github.com/repos/{Repository}/releases/{path}");
        request.Headers.UserAgent.ParseAdd("Omega-VI-Launcher");
        request.Headers.Accept.ParseAdd("application/vnd.github+json");
        using var response = await client.SendAsync(request, cancel);
        if (nightly && response.StatusCode == HttpStatusCode.NotFound) return null;
        if (ApiLimited(response.StatusCode))
        {
            if (nightly) return await FindOnWebAsync(client, tag, cancel);
            string? expected = tag == "latest" ? await LatestStableTagOnWebAsync(client, cancel) : tag;
            if (expected is null) return null;
            return await FindOnWebAsync(client, expected, cancel) ??
                throw new InvalidDataException("The requested release is unavailable.");
        }
        response.EnsureSuccessStatusCode();
        using var json = await JsonDocument.ParseAsync(await response.Content.ReadAsStreamAsync(cancel), cancellationToken: cancel);
        var release = Read(json.RootElement, nightly ? tag : null);
        if (tag != "latest" && tag != release.Tag) throw new InvalidDataException("The release returned the wrong tag.");
        return release;
    }

    internal static bool ApiLimited(HttpStatusCode status) =>
        status is HttpStatusCode.Forbidden or HttpStatusCode.TooManyRequests;

    /// The Main commit as git reads it. Unlike the API, this has no hourly limit per address.
    internal static async Task<string> LatestMainCommitAsync(HttpClient client, CancellationToken cancel)
    {
        using var request = new HttpRequestMessage(HttpMethod.Get, $"https://github.com/{Repository}.git/info/refs?service=git-upload-pack");
        request.Headers.UserAgent.ParseAdd("Omega-VI-Launcher");
        using var response = await client.SendAsync(request, cancel);
        response.EnsureSuccessStatusCode();
        return ReadMainCommit(await response.Content.ReadAsStringAsync(cancel));
    }

    internal static string ReadMainCommit(string refs)
    {
        // Each line starts with its own four-digit length.
        var match = Regex.Match(refs, @"^[0-9a-f]{4}([0-9a-f]{40}) refs/heads/Main$", RegexOptions.Multiline);
        return match.Success ? match.Groups[1].Value
            : throw new InvalidDataException("GitHub did not return the current Main commit.");
    }

    internal static async Task<string?> LatestStableTagOnWebAsync(HttpClient client, CancellationToken cancel)
    {
        const string path = "/" + Repository + "/releases/tag/";
        using var request = new HttpRequestMessage(HttpMethod.Head, $"https://github.com/{Repository}/releases/latest");
        using var response = await client.SendAsync(request, cancel);
        if (response.StatusCode == HttpStatusCode.NotFound) return null;
        response.EnsureSuccessStatusCode();
        var url = response.RequestMessage?.RequestUri;
        if (url is not null && url.Scheme == Uri.UriSchemeHttps && url.Host == "github.com" && url.IsDefaultPort &&
            url.AbsolutePath.StartsWith(path, StringComparison.Ordinal) && url.Query.Length == 0)
        {
            string tag = url.AbsolutePath[path.Length..];
            if (ValidTag(tag)) return tag;
        }
        throw new InvalidDataException("GitHub did not redirect to a published Stable tag.");
    }

    /// Null when a commit has no Nightly release yet.
    private static async Task<Release?> FindOnWebAsync(HttpClient client, string tag, CancellationToken cancel)
    {
        var url = new Uri($"https://github.com/{Repository}/releases/expanded_assets/{tag}");
        using var response = await client.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, cancel);
        if (IsNightlyTag(tag) && response.StatusCode == HttpStatusCode.NotFound) return null;
        response.EnsureSuccessStatusCode();
        if (response.RequestMessage?.RequestUri != url)
            throw new InvalidDataException("GitHub did not return the requested release assets.");
        await response.Content.LoadIntoBufferAsync(2 * 1024 * 1024, cancel);
        return ReadWebAssets(tag, await response.Content.ReadAsStringAsync(cancel));
    }

    internal static Release ReadWebAssets(string tag, string html)
    {
        if (!ValidTag(tag) && !IsNightlyTag(tag)) throw new InvalidDataException("Invalid release tag.");
        string[] names = [RunnerAsset, LauncherAsset, BundleAsset, OldBundleAsset, UnprefixedBundleAsset, "Omega Launcher.exe", "Omega-VI-Launcher.exe"];
        var assets = new Dictionary<string, Asset>(StringComparer.Ordinal);
        var rows = Regex.Matches(html, @"<li\b[^>]*>(.*?)</li>", RegexOptions.Singleline, TimeSpan.FromSeconds(2));
        foreach (Match row in rows)
        {
            string markup = row.Groups[1].Value;
            foreach (string name in names)
            {
                // Unlike the API, the release page leaves a plus sign unescaped.
                string path = $"/{Repository}/releases/download/{tag}/{Uri.EscapeDataString(name).Replace("%2B", "+")}";
                if (!markup.Contains($"href=\"{path}\"", StringComparison.Ordinal)) continue;
                if (Regex.Matches(markup, @"\bhref=", RegexOptions.None, TimeSpan.FromSeconds(1)).Count != 1)
                    throw new InvalidDataException("A GitHub asset row included multiple links.");
                var checksums = Regex.Matches(markup, @"\bvalue=""sha256:([a-fA-F0-9]{64})""",
                    RegexOptions.None, TimeSpan.FromSeconds(1));
                if (checksums.Count != 1 || !assets.TryAdd(name, new(new Uri("https://github.com" + path),
                        null, checksums[0].Groups[1].Value)))
                    throw new InvalidDataException($"GitHub did not return a unique checksum for {name}.");
            }
        }
        return new(tag, assets.GetValueOrDefault(RunnerAsset), assets.GetValueOrDefault(LauncherAsset) ??
            assets.GetValueOrDefault("Omega Launcher.exe") ?? assets.GetValueOrDefault("Omega-VI-Launcher.exe"),
            assets.GetValueOrDefault(BundleAsset) ??
            assets.GetValueOrDefault(UnprefixedBundleAsset) ?? assets.GetValueOrDefault(OldBundleAsset));
    }

    internal static async Task DownloadAsync(HttpClient client, Asset asset, string destination, CancellationToken cancel)
    {
        using var response = await client.GetAsync(asset.Url, HttpCompletionOption.ResponseHeadersRead, cancel);
        response.EnsureSuccessStatusCode();
        await using var input = await response.Content.ReadAsStreamAsync(cancel);
        await using var output = new FileStream(destination, FileMode.CreateNew, FileAccess.Write, FileShare.None, 65536, useAsync: true);
        using var digest = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        byte[] buffer = new byte[65536];
        long? expected = asset.Size ?? response.Content.Headers.ContentLength;
        long bytes = 0;
        int read;
        while ((read = await input.ReadAsync(buffer, cancel)) != 0)
        {
            bytes += read;
            if (bytes > Limit || bytes > expected) throw new InvalidDataException("The release download exceeded its size limit.");
            digest.AppendData(buffer.AsSpan(0, read));
            await output.WriteAsync(buffer.AsMemory(0, read), cancel);
        }
        if (bytes == 0 || (expected is not null && bytes != expected) ||
            !Convert.ToHexString(digest.GetHashAndReset()).Equals(asset.Digest, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("The download did not match the published release asset.");
    }

    internal static void ExtractBundleFile(ZipArchive bundle, string name, string destination)
    {
        var matches = bundle.Entries.Where(e => e.FullName == name).ToArray();
        if (matches.Length != 1 || matches[0].Length <= 0 || matches[0].Length > Limit)
            throw new InvalidDataException($"The release bundle has no valid {name}.");
        matches[0].ExtractToFile(destination);
    }
}
