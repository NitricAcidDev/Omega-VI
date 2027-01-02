using System.Globalization;
using System.Xml.Linq;

namespace OmegaLauncher.Web;

/// Finds the executable in a chosen game folder. This title keeps
/// game_scarlett_master.exe. Another GDK folder is accepted only when that
/// name is absent and MicrosoftGame.config names an executable that exists.
internal static class GameFolder
{
    internal const uint TitleId = 0x7952987A;

    internal static string? FindExecutable(string? folder, string titleExe)
    {
        if (string.IsNullOrWhiteSpace(folder)) return null;
        try
        {
            string root = folder.Trim();
            string tuned = Path.Combine(root, titleExe);
            if (File.Exists(tuned)) return Path.GetFullPath(tuned);
            if (ReadTitleId(root) == TitleId) return null;
            string? named = ReadExecutableName(root);
            if (named is null) return null;
            string exe = Path.Combine(root, named);
            return File.Exists(exe) ? Path.GetFullPath(exe) : null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or System.Xml.XmlException)
        {
            return null;
        }
    }

    internal static bool IsThisTitle(string exe, string titleExe)
    {
        if (Path.GetFileName(exe).Equals(titleExe, StringComparison.OrdinalIgnoreCase)) return true;
        string? directory = Path.GetDirectoryName(exe);
        return directory is not null && ReadTitleId(directory) == TitleId;
    }

    static uint? ReadTitleId(string folder)
    {
        string? manifest = FindManifest(folder);
        if (manifest is null) return null;
        var root = XDocument.Load(manifest).Root;
        string? id = root?.Elements().FirstOrDefault(child => child.Name.LocalName == "TitleId")?.Value;
        return id is not null && uint.TryParse(id, NumberStyles.HexNumber, CultureInfo.InvariantCulture, out uint titleId)
            ? titleId : null;
    }

    static string? ReadExecutableName(string folder)
    {
        string? manifest = FindManifest(folder);
        if (manifest is null) return null;
        var root = XDocument.Load(manifest).Root;
        string? name = root?.Descendants().FirstOrDefault(child => child.Name.LocalName == "Executable")
            ?.Attributes().FirstOrDefault(attribute => attribute.Name.LocalName == "Name")?.Value;
        if (string.IsNullOrWhiteSpace(name)) return null;
        string file = Path.GetFileName(name.Trim());
        return file.Length == 0 || file != name.Trim() ? null : file;
    }

    static string? FindManifest(string folder)
    {
        string primary = Path.Combine(folder, "MicrosoftGame.config");
        if (File.Exists(primary)) return primary;
        try
        {
            return Directory.EnumerateFiles(folder).FirstOrDefault(path =>
                Path.GetFileName(path).Equals("MicrosoftGame.config", StringComparison.OrdinalIgnoreCase));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }
}
