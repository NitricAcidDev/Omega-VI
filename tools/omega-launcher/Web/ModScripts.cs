using System.Text;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// The mod install scripts (scripts\Install-*.ps1 and the files they use), carried inside the
/// launcher. A standalone launcher has no checkout beside it, so it must not look for one: every
/// install unpacks its own copy into a temporary folder and runs that.
internal static class ModScripts
{
    internal const string ResourcePrefix = "mod-scripts/";

    /// One line of the installer's error output holds the reason in the script's own words.
    internal const string ReasonMark = "@@omega-reason ";

    /// Environment variable with the script's path, so no folder name is ever quoted into a command.
    internal const string ScriptVariable = "OMEGA_MOD_SCRIPT";

    /// Paths below scripts\, with '/' between folders. OmegaLauncher.csproj embeds the same files.
    internal static IEnumerable<string> Names(System.Reflection.Assembly assembly) =>
        assembly.GetManifestResourceNames()
            .Where(name => name.StartsWith(ResourcePrefix, StringComparison.Ordinal))
            .Select(name => name[ResourcePrefix.Length..].Replace('\\', '/'));

    internal static string? Read(System.Reflection.Assembly assembly, string name)
    {
        using var stream = Open(assembly, name);
        if (stream is null) return null;
        using var reader = new StreamReader(stream);
        return reader.ReadToEnd();
    }

    internal static void Unpack(System.Reflection.Assembly assembly, string folder)
    {
        foreach (string name in Names(assembly))
        {
            string target = Path.Combine(folder, name.Replace('/', Path.DirectorySeparatorChar));
            Directory.CreateDirectory(Path.GetDirectoryName(target)!);
            using var source = Open(assembly, name)!;
            using var file = File.Create(target);
            source.CopyTo(file); // The bytes as they are: Install-KeroseneTrailerTest checks its patch's hash.
        }
    }

    private static Stream? Open(System.Reflection.Assembly assembly, string name)
    {
        string wanted = ResourcePrefix + name;
        string? actual = assembly.GetManifestResourceNames().FirstOrDefault(resource => resource.Replace('\\', '/') == wanted);
        return actual is null ? null : assembly.GetManifestResourceStream(actual);
    }

    /// The PowerShell command that runs the script named by <see cref="ScriptVariable"/>. Progress
    /// bars are off because Windows PowerShell draws them so slowly that large downloads crawl.
    internal static string Command(IEnumerable<string> switches, string? releaseVersion)
    {
        var command = new StringBuilder(
            "$ProgressPreference='SilentlyContinue'; [Console]::OutputEncoding=New-Object Text.UTF8Encoding $false; " +
            "[Net.ServicePointManager]::SecurityProtocol=[Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12; " +
            "try { & $env:" + ScriptVariable);
        foreach (string name in switches)
        {
            if (!Regex.IsMatch(name, @"\A-[A-Za-z]+\z")) throw new ArgumentException("Not an installer switch: " + name);
            command.Append(' ').Append(name);
        }
        if (!string.IsNullOrWhiteSpace(releaseVersion))
        {
            if (!Regex.IsMatch(releaseVersion, @"\A[0-9A-Za-z.+-]+\z")) throw new ArgumentException("Not a release version.");
            command.Append(" -ReleaseVersion '").Append(releaseVersion).Append('\'');
        }
        command.Append("; exit 0 } catch { [Console]::Error.WriteLine('" + ReasonMark +
            "' + ($_.Exception.Message -replace '\\s+', ' ')); [Console]::Error.WriteLine(($_ | Out-String)); exit 1 }");
        return command.ToString();
    }

    /// Why the installer stopped, as one sentence, or null when it did not say.
    internal static string? Reason(string errors)
    {
        string? line = errors.Split('\n').Select(text => text.Trim())
            .FirstOrDefault(text => text.StartsWith(ReasonMark, StringComparison.Ordinal));
        string reason = line?[ReasonMark.Length..].Trim() ?? "";
        if (reason.Length == 0) return null;
        if (reason.Length > 300) reason = reason[..300].TrimEnd() + "…";
        return reason[^1] is '.' or '!' or '?' or '…' ? reason : reason + ".";
    }

    /// The release a mod's Install button asks for: the newest compatible one the launcher knows,
    /// never an older one than is installed, or null to let the install script choose.
    internal static string? ReleaseToInstall(string? installed, string? newest) =>
        newest is not null && ModReleases.NeedsUpdate(installed, newest) ? newest
            : ModReleases.Compare(installed, installed) is null ? null : installed;
}
