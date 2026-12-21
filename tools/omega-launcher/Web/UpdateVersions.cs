using System.Globalization;

namespace OmegaLauncher.Web;

internal static class UpdateVersions
{
    internal static bool? ReleaseIsNewer(string tag, string? installedVersion, string? installedBuild,
        string? publishedCommit = null, string? installedCommit = null)
    {
        if (!tag.StartsWith('v')) return null;
        var number = tag.AsSpan(1);
        // Releases made before the three-part version used the commit count as their tag.
        if (int.TryParse(number, NumberStyles.None, CultureInfo.InvariantCulture, out int releaseBuild))
            return int.TryParse(installedBuild, NumberStyles.None, CultureInfo.InvariantCulture, out int build)
                ? releaseBuild > build : null;
        var release = ParseReleaseVersion(number);
        if (release is null) return null;
        var installed = ParseReleaseVersion(installedVersion.AsSpan());
        return installed is null || release > installed ||
            (release == installed && StandaloneRelease.ValidCommit(publishedCommit) &&
             StandaloneRelease.ValidCommit(installedCommit) && publishedCommit != installedCommit);
    }

    private static Version? ParseReleaseVersion(ReadOnlySpan<char> value) =>
        Version.TryParse(value, out var version) && version.Build >= 0 && version.Revision == -1
            ? version : null;
}
