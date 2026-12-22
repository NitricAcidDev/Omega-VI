using System.Text;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    // The runner reads this for its F1 menu and overlays (omega_theme.rs):
    // "current=<id>", then "id|name|background|accent|second" for each custom theme.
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
            File.WriteAllText(Path.Combine(OmegaPaths.Root, "theme.txt"), text.ToString());
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            // The game keeps the theme it had.
        }
    }
}
