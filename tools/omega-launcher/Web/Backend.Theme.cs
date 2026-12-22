using System.Text;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    // Shared with the runner's F1 menu and overlays (omega_theme.rs), which
    // rewrites "current=<id>" when a theme is picked there. Then
    // "id|name|background|accent|second" for each custom theme.
    private static string ThemeFile => Path.Combine(OmegaPaths.Root, "theme.txt");

    // Null when there is no file or no theme in it, "" when it cannot be read.
    private static string? ReadGameTheme()
    {
        try
        {
            return File.ReadLines(ThemeFile).FirstOrDefault(line => line.StartsWith("current=", StringComparison.Ordinal))?[8..].Trim();
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException)
        {
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return "";
        }
    }

    private static void SaveGameTheme(string current, JsonArray? custom)
    {
        static string Field(JsonNode? node) => Regex.Replace(node?.ToString() ?? "", @"[|\r\n]", " ").Trim();
        var text = new StringBuilder().Append("current=").Append(Regex.Replace(current, @"[\r\n]", "")).Append('\n');
        foreach (JsonNode? theme in custom ?? [])
        {
            if (theme is not JsonObject t) continue;
            text.AppendJoin('|', Field(t["id"]), Field(t["name"]), Field(t["bg"]), Field(t["accent"]), Field(t["accent2"])).Append('\n');
        }
        try
        {
            Directory.CreateDirectory(OmegaPaths.Root);
            File.WriteAllText(ThemeFile, text.ToString());
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // The game keeps the theme it had.
        }
    }
}
