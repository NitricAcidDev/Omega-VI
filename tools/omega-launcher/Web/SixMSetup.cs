using System.Net;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

internal static class SixMSetup
{
    private const string ReleaseApi = "https://api.github.com/repos/PlaySixM/launcher/releases/latest";
    private const string ReleaseRoot = "https://github.com/PlaySixM/launcher/releases/download/";
    private const long MaximumBytes = 1024L * 1024 * 1024;
    private static readonly HttpClient Client = new()
    {
        Timeout = TimeSpan.FromSeconds(30),
        DefaultRequestHeaders = { { "User-Agent", "OmegaLauncher/1.0" } },
    };

    internal static Task DownloadAsync(string destination, CancellationToken cancellation, string? releaseTag = null) =>
        DownloadAsync(Client, destination, cancellation, releaseTag);

    internal static async Task DownloadAsync(HttpClient client, string destination, CancellationToken cancellation, string? releaseTag)
    {
        var (url, size, digest) = await ResolveSetupAsync(client, releaseTag, cancellation);
        using var download = await client.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, cancellation);
        download.EnsureSuccessStatusCode();
        await using var input = await download.Content.ReadAsStreamAsync(cancellation);
        await using var output = new FileStream(destination, FileMode.CreateNew, FileAccess.Write, FileShare.None,
            bufferSize: 128 * 1024, useAsync: true);
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        byte[] buffer = new byte[128 * 1024];
        long received = 0;
        int read;
        while ((read = await input.ReadAsync(buffer, cancellation)) != 0)
        {
            received += read;
            if (received > (size ?? MaximumBytes)) throw new InvalidDataException("SixM setup exceeded its size limit.");
            hash.AppendData(buffer.AsSpan(0, read));
            await output.WriteAsync(buffer.AsMemory(0, read), cancellation);
        }
        if (received == 0 || (size is long expected && received != expected) || !Convert.ToHexString(hash.GetHashAndReset()).Equals(digest, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("SixM setup did not match the published checksum.");
    }

    private static async Task<(string Url, long? Size, string Digest)> ResolveSetupAsync(
        HttpClient client, string? releaseTag, CancellationToken cancellation)
    {
        using var response = await client.GetAsync(ReleaseEndpoint(releaseTag), cancellation);
        if (response.StatusCode is not (HttpStatusCode.Forbidden or HttpStatusCode.TooManyRequests))
        {
            response.EnsureSuccessStatusCode();
            await using var json = await response.Content.ReadAsStreamAsync(cancellation);
            using var document = await JsonDocument.ParseAsync(json, cancellationToken: cancellation);
            var (url, size, digest) = ReadAsset(document.RootElement, releaseTag);
            return (url, size, digest);
        }

        if (releaseTag is null)
        {
            string page = await client.GetStringAsync("https://sixm.win/download/", cancellation);
            var (url, digest) = ReadPublisherAsset(page);
            return (url, null, digest);
        }

        string filename = $"SixM-Setup-{releaseTag}.exe";
        string setup = $"{ReleaseRoot}{releaseTag}/{filename}";
        string checksum = await client.GetStringAsync(setup + ".sha256", cancellation);
        return (setup, null, ReadPublishedChecksum(checksum, filename));
    }

    internal static (string Url, string Digest) ReadPublisherAsset(string page)
    {
        var links = Regex.Matches(page,
            "href=\"(https://downloads\\.sixm\\.win/releases/[0-9]+(?:\\.[0-9]+){2,3}/SixM%20Setup\\.exe)\"");
        var hashes = Regex.Matches(page,
            "<code class=\"installer-checksum hash\">\\s*([0-9a-fA-F]{64})\\s*</code>");
        if (links.Count != 1 || hashes.Count != 1)
            throw new InvalidDataException("SixM's download page did not provide a unique setup and checksum.");
        return (links[0].Groups[1].Value, hashes[0].Groups[1].Value);
    }

    internal static string ReadPublishedChecksum(string content, string filename)
    {
        var checksum = Regex.Match(content.Trim(), @"\A([0-9a-fA-F]{64})[ \t]+\*?" + Regex.Escape(filename) + @"\z");
        if (!checksum.Success) throw new InvalidDataException("The official SixM checksum does not match the requested installer.");
        return checksum.Groups[1].Value;
    }

    internal static string ReleaseEndpoint(string? tag)
    {
        if (tag is null) return ReleaseApi;
        if (!IsReleaseTag(tag)) throw new InvalidDataException("The SixM update has an invalid release tag.");
        return ReleaseApi[..^"latest".Length] + "tags/" + tag;
    }

    private static bool IsReleaseTag(string tag) => Regex.IsMatch(tag, @"\Av[0-9]+\.[0-9]+\.[0-9]+\z");

    internal static (string Url, long Size, string Digest) ReadAsset(JsonElement release, string? expectedTag = null)
    {
        string? tag = release.GetProperty("tag_name").GetString();
        if (tag is null || !IsReleaseTag(tag) || (expectedTag is not null && tag != expectedTag) ||
            release.GetProperty("draft").GetBoolean())
            throw new InvalidDataException("The official SixM release has an unexpected version.");

        string name = $"SixM-Setup-{tag}.exe";
        string url = $"{ReleaseRoot}{tag}/{name}";
        foreach (JsonElement asset in release.GetProperty("assets").EnumerateArray())
        {
            if (asset.GetProperty("name").GetString() != name) continue;
            string? digest = asset.GetProperty("digest").GetString();
            long size = asset.GetProperty("size").GetInt64();
            if (asset.GetProperty("browser_download_url").GetString() == url &&
                size is > 0 and <= MaximumBytes && digest is not null && Regex.IsMatch(digest, @"\Asha256:[0-9a-fA-F]{64}\z"))
                return (url, size, digest[7..]);
            break;
        }
        throw new InvalidDataException("The official SixM installer has no valid release checksum.");
    }
}
