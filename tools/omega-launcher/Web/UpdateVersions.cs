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

    /// Whether the installed build still has to be replaced by the Stable release `tag`.
    /// `pending`: Stable was picked and nothing has shown the release to be installed since.
    /// A commit that cannot be compared leaves the answer as it was.
    internal static bool RollBackNeeded(string tag, string? installedVersion, string? publishedCommit,
        string? installedCommit, bool pending)
    {
        if (!StandaloneRelease.ValidCommit(publishedCommit) || !StandaloneRelease.ValidCommit(installedCommit))
            return pending;
        if (publishedCommit == installedCommit) return false;
        // A release with a higher number is an ordinary update, unless the channel was switched.
        return pending || GoesBack(tag, installedVersion);
    }

    /// Whether installing the Stable release `tag` goes back to an older build. A higher release
    /// number is newer than any build made before it; at the same number a Nightly is newer.
    internal static bool GoesBack(string tag, string? installedVersion) =>
        !(tag.StartsWith('v') && ParseReleaseVersion(tag.AsSpan(1)) is { } release &&
          ParseReleaseVersion(installedVersion.AsSpan()) is { } installed && release > installed);

    /// Whether a Stable release may install by itself: only a higher version (the published
    /// build of the installed version stays a choice), and one try a day for each release,
    /// so a failed or stopped update does not start again each time the launcher opens.
    internal static bool InstallsItself(string tag, string? installedVersion, string? lastTry, DateTimeOffset now) =>
        tag.StartsWith('v') && ParseReleaseVersion(tag.AsSpan(1)) is { } release &&
        ParseReleaseVersion(installedVersion.AsSpan()) is { } installed && release > installed && !TriedLately(tag, lastTry, now);

    internal static bool TriedLately(string tag, string? lastTry, DateTimeOffset now) =>
        lastTry?.Split(' ') is [var tried, var at] && tried == tag &&
        DateTimeOffset.TryParse(at, CultureInfo.InvariantCulture, DateTimeStyles.RoundtripKind, out var when) &&
        when <= now && now - when < TimeSpan.FromDays(1);

    internal static string Try(string tag, DateTimeOffset now) => $"{tag} {now.ToString("o", CultureInfo.InvariantCulture)}";

    private static Version? ParseReleaseVersion(ReadOnlySpan<char> value) =>
        Version.TryParse(value, out var version) && version.Build >= 0 && version.Revision == -1
            ? version : null;
}
