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
    internal const string BundleAsset = "Omega-VI-Windows-x64.zip";
    private const long Limit = 256L * 1024 * 1024;

    internal sealed record Asset(Uri Url, long Size, string Digest);
    internal sealed record Release(string Tag, Asset? Runner, Asset? Launcher, Asset? Bundle);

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
            if (name is not (RunnerAsset or LauncherAsset or BundleAsset or "Omega Launcher.exe" or "Omega-VI-Launcher.exe"))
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
            assets.GetValueOrDefault(BundleAsset));
    }

    internal static async Task<Release> FindAsync(HttpClient client, string tag, CancellationToken cancel) =>
        await FindPublishedAsync(client, tag, cancel) ?? throw new InvalidDataException("The requested release is unavailable.");

    internal static async Task<Release?> FindNightlyAsync(HttpClient client, string commit, CancellationToken cancel)
    {
        if (!ValidCommit(commit)) throw new InvalidDataException("Invalid Main commit.");
        var release = await FindPublishedAsync(client, "nightly-" + commit, cancel);
        return release is { Runner: not null, Launcher: not null } ? release : null;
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
        response.EnsureSuccessStatusCode();
        using var json = await JsonDocument.ParseAsync(await response.Content.ReadAsStreamAsync(cancel), cancellationToken: cancel);
        var release = Read(json.RootElement, nightly ? tag : null);
        if (tag != "latest" && tag != release.Tag) throw new InvalidDataException("The release returned the wrong tag.");
        return release;
    }

    internal static async Task DownloadAsync(HttpClient client, Asset asset, string destination, CancellationToken cancel)
    {
        using var response = await client.GetAsync(asset.Url, HttpCompletionOption.ResponseHeadersRead, cancel);
        response.EnsureSuccessStatusCode();
        await using var input = await response.Content.ReadAsStreamAsync(cancel);
        await using var output = new FileStream(destination, FileMode.CreateNew, FileAccess.Write, FileShare.None, 65536, useAsync: true);
        using var digest = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        byte[] buffer = new byte[65536];
        long bytes = 0;
        int read;
        while ((read = await input.ReadAsync(buffer, cancel)) != 0)
        {
            bytes += read;
            if (bytes > asset.Size) throw new InvalidDataException("The release download exceeded its published size.");
            digest.AppendData(buffer.AsSpan(0, read));
            await output.WriteAsync(buffer.AsMemory(0, read), cancel);
        }
        if (bytes != asset.Size || !Convert.ToHexString(digest.GetHashAndReset()).Equals(asset.Digest, StringComparison.OrdinalIgnoreCase))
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
