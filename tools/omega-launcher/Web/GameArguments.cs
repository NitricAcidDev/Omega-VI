using System.Text;

namespace OmegaLauncher.Web;

/// The Settings list of launch arguments, as the game gets them.
internal static class GameArguments
{
    /// Rows without line breaks or surrounding space; null when none are left.
    internal static string[]? Clean(string[]? rows)
    {
        var kept = rows?.Select(r => (r ?? "").Replace('\r', ' ').Replace('\n', ' ').Trim())
            .Where(r => r.Length > 0).ToArray();
        return kept is { Length: > 0 } ? kept : null;
    }

    /// Splits each row at spaces; double quotes keep spaces inside one argument.
    internal static List<string> Split(string[]? rows)
    {
        var result = new List<string>();
        foreach (string row in rows ?? [])
        {
            var word = new StringBuilder();
            bool quoted = false, started = false;
            foreach (char c in row)
            {
                if (c == '"') { quoted = !quoted; started = true; }
                else if (char.IsWhiteSpace(c) && !quoted)
                {
                    if (started) result.Add(word.ToString());
                    word.Clear();
                    started = false;
                }
                else { word.Append(c); started = true; }
            }
            if (started) result.Add(word.ToString());
        }
        return result;
    }
}
