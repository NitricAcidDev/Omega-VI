using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.RegularExpressions;

namespace OmegaLauncher.Web;

/// What names this PC and its player: taken out of every text of a bug report.
internal sealed record RedactionIdentity(
    string? UserName = null,
    string? MachineName = null,
    string? ProfileFolder = null,
    IReadOnlyList<string?>? OmegaFolders = null,
    string? Checkout = null,
    IReadOnlyList<string?>? GameFolders = null,
    IReadOnlyList<string?>? OtherNames = null);

/// Takes personal data and secrets out of text, a line at a time, so a log never has to be held
/// whole and no rule can be cut in two by a read boundary. Addresses in memory, module+offset,
/// version numbers and shader hashes stay: a report without them cannot be diagnosed.
/// When unsure, it removes.
internal sealed class LogRedactor
{
    /// A longer line is left out whole: cutting it could split a secret into two harmless looking halves.
    internal const int MaxLine = 32 * 1024;
    internal const string LongLine = "[very long line removed]";
    private const string UnreadableLine = "[line removed: it could not be checked]";

    private const RegexOptions Options = RegexOptions.IgnoreCase | RegexOptions.CultureInvariant;
    private static readonly TimeSpan Patience = TimeSpan.FromSeconds(2);

    private static Regex Rule(string pattern) => new(pattern, Options, Patience);

    private static readonly Regex Webhook = Rule(@"(/api/(?:v\d+/)?webhooks/)[^\s""'<>?#]+");
    private static readonly Regex UrlUser = Rule(@"(?<=://)[^\s/""'<>?#]+@");
    private static readonly Regex UrlQuery = Rule(@"(?<![A-Za-z0-9+.-])([a-z][a-z0-9+.-]{1,20}://[^\s""'<>?#]*)[?#][^\s""'<>]*");

    private static readonly Regex KnownToken = Rule(
        @"(?<![\w-])(?:eyJ[\w-]{6,}\.[\w-]{6,}\.[\w-]{6,}|gh[pousr]_\w{20,}|github_pat_\w{20,}|sk-[\w-]{20,}|AKIA[0-9A-Z]{16}|[MNO][A-Za-z0-9_-]{23,28}\.[A-Za-z0-9_-]{6}\.[A-Za-z0-9_-]{27,})");
    private static readonly Regex Bearer = Rule(@"(?<![\w-])(bearer|basic)(\s+)(?=[A-Za-z+/_.~=-]*\d)[A-Za-z0-9+/_.~=-]{8,}");
    private static readonly Regex StrongSecret = Rule(
        @"(?<![\w.-])([\w.-]{0,64}?(?:password|passwd|pwd|secret|token|cookie|authorization|api[_-]?key|recovery[_ -]?code)[\w-]{0,32}[""']?\s*[:=]\s*[""']?)(?!<)[^\s""'&;,]{4,}");
    private static readonly Regex WeakSecret = Rule(
        @"(?<![\w.-])([\w.-]{0,64}?(?:key|auth|session|license)[\w.-]{0,32}[""']?\s*[:=]\s*[""']?)(?!0x)(?=[A-Za-z+/_.=-]*\d)[A-Za-z0-9+/_.=-]{8,}");
    private static readonly Regex SpacedSecret = Rule(
        @"((?:token|key|secret|password|auth|session|cookie)s?\s+(?:is\s+)?[""']?)(?!0x)(?=[A-Za-z+/_=-]*\d)[A-Za-z0-9+/_=-]{16,}");

    private static readonly Regex Email = Rule(@"(?<![\w.+-])[\w.+-]+(?:@|%40)[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}");

    // Folders in the middle of a path may hold spaces; a file name with a known ending closes the path.
    private const string Separator = @"(?:\\+|/+)";
    private const string Segment = @"(?:(?!\.(?:exe|dll|asi|log|txt|ini|json|toml|rpf|ps1|bin|dat|zip)[\s),;])[^\\/:*?""<>|\r\n]){1,120}";
    private const string Leaf = @"[^\\/:*?""<>|\s,;)\]'}]*";
    private static readonly Regex UsersFolder = Rule(
        @"(?<![A-Za-z0-9])[A-Za-z]:" + Separator + "Users" + Separator + @"(?:[^\\/:*?""<>|\r\n]{1,80}(?=[\\/])|" + Leaf + ")");
    private static readonly Regex OtherUsersFolder = Rule(@"(?<=[\\/]Users[\\/]{1,4})[^\\/:*?""<>|\s,;)\]'}]+(?=[\\/])");
    private static readonly Regex OmegaUnderProfile = Rule(@"<profile>" + Separator + "AppData" + Separator + "Local" + Separator + @"Omega(?![\w-])");
    private static readonly Regex UnderProfile = Rule(@"<profile>" + Separator + "(?:" + Segment + Separator + ")*(" + Leaf + ")");
    private static readonly Regex DrivePath = Rule(
        @"(?<![A-Za-z0-9])[A-Za-z]:" + Separator + @"(?![\\/]*(?:Windows(?![\w ])|Program Files|Users[\\/]))(?:" + Segment + Separator + ")*(" + Leaf + ")");
    private static readonly Regex SharePath = Rule(
        @"(?<![\w>)\\/:.])\\{2,}[\w.$-]+\\+(?:" + Segment + @"\\+)*(" + Leaf + ")");

    private static readonly Regex ComputerName = Rule(@"(?<![\w-])(?:DESKTOP|LAPTOP)-[A-Z0-9]{6,8}(?![\w-])");
    private static readonly Regex Sid = Rule(@"(?<![\w-])S-1-\d+(?:-\d+)+");
    private static readonly Regex NamedValue = Rule(
        @"((?<![A-Za-z])(?:gamer[_ ]?tag|user[_ ]?name|nick(?:name)?|player[_ ]?name|persona|display[_ ]?name)[""']?\s*[:=]\s*)(?!<)(?:""[^""]*""|'[^']*'|[^\s,;)\]}""'|][^,;)\]}""'|]*?(?=\s+[\w.]+=|\s*[,;)\]}""'|]|\s*$))");
    private static readonly Regex NamedId = Rule(
        @"((?<![A-Za-z])(?:xuid|xbox[_ ]?(?:user[_ ]?)?id|user[_ ]?id|client[_ ]?id|account[_ ]?id|discord[_ ]?id|guild[_ ]?id|channel[_ ]?id)[""']?\s*[:=#]?\s*[""']?)\d{5,20}");
    // Discord ids are 17 to 20 digits, Xbox user ids 16 beginning 25. The largest u64 is a counter value.
    private static readonly Regex LongId = Rule(@"(?<![\w.+-])(?!18446744073709551615)(?:\d{17,20}|25\d{14})(?![\w.])");
    private const string Meeting = "(?:lobby|session|join|invite|room|party)";
    private static readonly Regex CodeAssigned = Rule(
        @"((?<![A-Za-z])" + Meeting + @"(?:[ _-]?(?:code|id))?[""']?\s*[:=#]\s*[""']?)(?:(?=[A-Za-z-]*\d)[A-Za-z0-9-]{4,}|(?-i:[A-Z]{4,}))");
    private static readonly Regex CodeNamed = Rule(
        @"((?<![A-Za-z])" + Meeting + @"[ _-]?(?:code|id)\s+(?:is\s+)?[""']?)(?:(?=[A-Za-z-]*\d)[A-Za-z0-9-]{4,}|(?-i:[A-Z]{4,}))");
    private static readonly Regex CodeBare = Rule(
        @"((?<![A-Za-z])(?:lobby|join|joined|invite)\s+[""']?)(?-i:(?=[A-Z0-9-]*\d)(?=[A-Z0-9-]*[A-Z])[A-Z0-9-]{4,})(?![A-Za-z0-9])");
    private static readonly Regex ServerName = Rule(
        @"((?<![A-Za-z])(?:server|relay|host|endpoint|address|connect(?:ed|ing)?(?: to)?)\s*[=: ]\s*[""']?)[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+(?=:\d{2,5})");

    private static readonly Regex Mac = Rule(@"(?<![\w:-])(?:[0-9A-F]{2}[:-]){5}[0-9A-F]{2}(?![\w:-])");
    private const string Octet = @"(?:25[0-5]|2[0-4]\d|1?\d?\d)";
    private static readonly Regex Ipv4 = Rule(@"(?<![\d.])" + Octet + @"(?:\." + Octet + @"){3}(?!\d|\.\d)");
    private static readonly Regex Ipv6 = Rule(
        @"(?<![\w:.])[0-9A-F]{0,4}(?::[0-9A-F]{0,4}){2,7}(?:(?:\.\d{1,3}){3})?(?![\w:])");
    private static readonly Regex VersionBefore = Rule(
        @"(?:(?<![A-Za-z])(?:v|ver|version|fileversion|productversion|driver|driver_umd|driver_version|build|series [xs]|sdk|runtime|agility|dlss|streamline)[\s""'=:(]{0,4}|(?<![A-Za-z])v)$");

    /// Names that are also ordinary words: replaced only where the text says they are a name.
    private static readonly HashSet<string> CommonWords = new(StringComparer.OrdinalIgnoreCase)
    {
        "admin", "administrator", "code", "data", "default", "desktop", "error", "file", "game", "gamer", "games",
        "guest", "home", "info", "key", "log", "mod", "mods", "omega", "owner", "pc", "player", "public", "root",
        "system", "test", "user", "windows", "workgroup",
    };

    private readonly List<(Regex Find, string Put)> folders = [];
    private readonly List<(Regex Find, string Put)> names = [];

    internal LogRedactor(RedactionIdentity identity)
    {
        var known = new List<(string Path, string Put)>();
        void Folder(string? path, string put)
        {
            path = path?.Trim().TrimEnd('\\', '/');
            // A bare drive would swallow every path on it; the path rules handle what is under it.
            if (path is { Length: > 3 }) known.Add((path, put));
        }
        Folder(identity.ProfileFolder, "<profile>");
        foreach (string? omega in identity.OmegaFolders ?? []) Folder(omega, "<omega>");
        Folder(identity.Checkout, "<repo>");
        foreach (string? game in identity.GameFolders ?? [])
            Folder(game, @"<path>\" + LastPart(game));
        foreach (var (path, put) in known.OrderByDescending(entry => entry.Path.Length))
        {
            string pattern = string.Join(@"[\\/]+", path.Split(['\\', '/'], StringSplitOptions.RemoveEmptyEntries).Select(Regex.Escape));
            folders.Add((Rule(pattern + @"(?![\p{L}\p{N}_-])"), put.Replace("$", "$$")));
        }

        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        void Name(string? name, string put)
        {
            name = name?.Trim();
            if (string.IsNullOrEmpty(name) || !seen.Add(name)) return;
            string word = Regex.Escape(name);
            const string end = @"(?![\p{L}\p{N}])";
            names.Add(name.Length < 2 || CommonWords.Contains(name)
                ? (Rule(@"(?<=(?<![\p{L}\p{N}])(?:user|username|owner|account|computer|machine|host)\s*[=:]\s*[""']?)" + word + end), put)
                : (Rule(@"(?<![\p{L}\p{N}])" + word + end), put));
            // The short (8.3) form Windows makes of a long name.
            string plain = new(name.Where(c => c is not (' ' or '.')).ToArray());
            if (plain.Length > 8 || (plain.Length != name.Length && plain.Length > 0))
                names.Add((Rule(@"(?<![\p{L}\p{N}])" + Regex.Escape(plain[..Math.Min(6, plain.Length)]) + @"~\d{1,2}" + end), put));
        }
        Name(identity.UserName, "<user>");
        Name(LastPart(identity.ProfileFolder), "<user>");
        Name(identity.MachineName, "<computer>");
        foreach (string? other in identity.OtherNames ?? []) Name(other, "<name>");
    }

    private static string LastPart(string? path) =>
        path?.TrimEnd('\\', '/').Split('\\', '/').LastOrDefault() ?? "";

    internal string Redact(string text)
    {
        using var writer = new StringWriter { NewLine = "\n" };
        Redact(new StringReader(text), writer);
        string result = writer.ToString();
        return text.EndsWith('\n') || result.Length == 0 ? result : result[..^1];
    }

    internal void Redact(TextReader input, TextWriter output)
    {
        var buffer = new char[4096];
        var line = new StringBuilder();
        bool tooLong = false;
        void End()
        {
            if (line.Length > 0 && line[^1] == '\r') line.Length--;
            output.WriteLine(tooLong ? LongLine : RedactLine(line.ToString()));
            line.Clear();
            tooLong = false;
        }
        int read;
        while ((read = input.Read(buffer, 0, buffer.Length)) > 0)
        {
            foreach (char c in buffer.AsSpan(0, read))
            {
                if (c == '\n') End();
                else if (tooLong) continue;
                else if (line.Length >= MaxLine) { tooLong = true; line.Clear(); }
                else line.Append(c);
            }
        }
        if (line.Length > 0 || tooLong) End();
    }

    private string RedactLine(string line)
    {
        try
        {
            if (line.Contains("://", StringComparison.Ordinal))
            {
                line = Webhook.Replace(line, "$1<secret>");
                line = UrlUser.Replace(line, "<secret>@");
                line = UrlQuery.Replace(line, "$1?<removed>");
            }
            line = KnownToken.Replace(line, "<secret>");
            line = Bearer.Replace(line, "$1$2<secret>");
            line = StrongSecret.Replace(line, "$1<secret>");
            line = WeakSecret.Replace(line, "$1<secret>");
            line = SpacedSecret.Replace(line, "$1<secret>");
            line = Email.Replace(line, "<email>");

            foreach (var (find, put) in folders) line = find.Replace(line, put);
            line = UsersFolder.Replace(line, "<profile>");
            line = OtherUsersFolder.Replace(line, "<user>");
            line = OmegaUnderProfile.Replace(line, "<omega>");
            line = UnderProfile.Replace(line, @"<path>\$1");
            line = DrivePath.Replace(line, @"<path>\$1");
            line = SharePath.Replace(line, @"<path>\$1");

            foreach (var (find, put) in names) line = find.Replace(line, put);
            line = ComputerName.Replace(line, "<computer>");
            line = Sid.Replace(line, "<sid>");
            line = NamedValue.Replace(line, "$1<name>");
            line = NamedId.Replace(line, "$1<id>");
            line = LongId.Replace(line, "<id>");
            line = CodeAssigned.Replace(line, "$1<code>");
            line = CodeNamed.Replace(line, "$1<code>");
            line = CodeBare.Replace(line, "$1<code>");
            line = ServerName.Replace(line, "$1<address>");

            line = Mac.Replace(line, "<mac>");
            line = Ipv6.Replace(line, match => IsAddress(match.Value) ? "<ip>" : match.Value);
            string before = line;
            return Ipv4.Replace(line, match =>
                // Loopback and "any" say nothing about anybody.
                match.Value.StartsWith("127.", StringComparison.Ordinal) || match.Value.StartsWith("0.", StringComparison.Ordinal)
                || VersionBefore.IsMatch(before[Math.Max(0, match.Index - 32)..match.Index])
                    ? match.Value : "<ip>");
        }
        catch (RegexMatchTimeoutException) { return UnreadableLine; }
    }

    // A digit is asked for so Rust paths such as add::face stay; ::1 is loopback.
    private static bool IsAddress(string text) =>
        text != "::1" && text.Any(char.IsAsciiDigit) && IPAddress.TryParse(text, out var address)
        && address.AddressFamily == AddressFamily.InterNetworkV6;
}
