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

    internal static async Task DownloadAsync(string destination, CancellationToken cancellation, string? releaseTag = null)
    {
        using var response = await Client.GetAsync(ReleaseEndpoint(releaseTag), cancellation);
        response.EnsureSuccessStatusCode();
        using var document = JsonDocument.Parse(await response.Content.ReadAsStreamAsync(cancellation));
        var (url, size, digest) = ReadAsset(document.RootElement, releaseTag);

        using var download = await Client.GetAsync(url, HttpCompletionOption.ResponseHeadersRead, cancellation);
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
            if (received > size) throw new InvalidDataException("SixM setup exceeded its published size.");
            hash.AppendData(buffer.AsSpan(0, read));
            await output.WriteAsync(buffer.AsMemory(0, read), cancellation);
        }
        if (received != size || !Convert.ToHexString(hash.GetHashAndReset()).Equals(digest, StringComparison.OrdinalIgnoreCase))
            throw new InvalidDataException("SixM setup did not match the published checksum.");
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
