using System.IO.Compression;
using OmegaLauncher.Web;

/// Synthetic names and values only.
internal static class BugReportTests
{
    internal static void Run(Action<bool, string> check)
    {
        var redactor = new LogRedactor(new(
            UserName: "Jane Roe",
            MachineName: "ROE-TOWER",
            ProfileFolder: @"C:\Users\Jane Roe",
            OmegaFolders: [@"C:\Users\Jane Roe\AppData\Local\Omega"],
            Checkout: @"D:\Work\omega",
            GameFolders: [@"E:\Jane Roe stuff\GameDump"],
            OtherNames: ["NightRider"]));

        void Is(string input, string expected, string name)
        {
            string got = redactor.Redact(input);
            check(got == expected, $"{name}: got '{got}'");
        }
        void Gone(string input, string secret, string name)
        {
            string got = redactor.Redact(input);
            check(!got.Contains(secret, StringComparison.OrdinalIgnoreCase), $"{name}: got '{got}'");
        }
        void Kept(string input) => Is(input, input, "kept for diagnosis");

        Is(@"loaded C:\Users\Jane Roe\AppData\Local\Omega\mods\A.dll", @"loaded <omega>\mods\A.dll", "Omega folder");
        Is(@"c:/users/JANE ROE/appdata/local/omega/mods/A.dll", "<omega>/mods/A.dll", "case and forward slashes");
        Gone(@"{""path"":""C:\\Users\\Jane Roe\\Documents\\a.txt""}", "Jane", "JSON-escaped path");
        Is(@"C:\Users\JANERO~1\AppData\Local\Omega\x.log", @"<omega>\x.log", "8.3 profile folder");
        Gone("short name JANERO~1 here", "JANERO", "8.3 name outside a path");
        Is(@"open C:\Users\Someone Else\Private Things\notes.txt", @"open <path>\notes.txt", "another profile");
        Gone(@"\Device\HarddiskVolume3\Users\other\a", "other", "device path");
        Gone("user jane roe signed in", "jane roe", "user name as a word");
        Kept("Janet and Roebuck");
        Gone("on ROE-TOWER now", "ROE-TOWER", "computer name");
        Gone("on DESKTOP-AB12CD3 now", "DESKTOP-AB12CD3", "default computer name");
        Gone("profile NightRider loaded", "NightRider", "profile name");
        Is(@"exe E:\Jane Roe stuff\GameDump\game.exe", @"exe <path>\GameDump\game.exe", "game folder");
        Is(@"from F:\Private Folder\sub\tool.dll", @"from <path>\tool.dll", "other path");
        Is(@"from \\nas\share\private\tool.dll", @"from <path>\tool.dll", "network path");
        Is(@"src D:\Work\omega\scripts\a.ps1", @"src <repo>\scripts\a.ps1", "checkout");
        Kept(@"core C:\Windows\System32\DriverStore\nvngx.dll");
        Kept(@"{""core"":""C:\\Windows\\System32\\nvngx.dll""}");
        Kept(@"at C:\Program Files (x86)\Steam\steam.dll");

        var word = new LogRedactor(new(UserName: "game", ProfileFolder: @"C:\Users\game"));
        check(word.Redact("the game started, user=game") == "the game started, user=<user>"
            && word.Redact(@"C:\Users\game\Desktop\a.txt") == @"<path>\a.txt", "a user name that is a common word");

        Gone("mail jane.q@example.com now", "example.com", "e-mail");
        Is("peer 192.168.1.20:7777 joined the game", "peer <ip>:7777 joined the game", "IPv4");
        Gone("at 10.20.30.40.", "10.20.30.40", "IPv4 before a full stop");
        Gone("from fe80::1c2d:3e4f:5a6b:7c8d%12", "1c2d", "IPv6");
        Gone("from 2001:db8:0:0:0:0:2:1", "db8", "full IPv6");
        Gone("adapter AA:BB:CC:11:22:33", "11:22:33", "hardware address");
        Is("get https://host.test/a/b?user=x&sig=y#z", "get https://host.test/a/b?<removed>", "URL query");
        Gone("https://bob:pw@host.test/", "bob", "URL login");
        Gone("https://discord.test/api/webhooks/1/abcDEF", "abcDEF", "webhook");
        Gone("Authorization: Bearer abc123def456ghi789", "abc123", "bearer token");
        Gone("token=abcd1234efgh5678", "abcd1234", "token");
        Gone("\"password\": \"hunter22\"", "hunter22", "password in JSON");
        Gone("session_key=Qm9ndXM0ZmFrZXZhbHVl", "Qm9ndXM", "session key");
        Gone("secret 0123456789abcdef0123456789abcdef", "0123456789abcdef", "secret without a sign");
        Gone("cookie: s9d8f7g6h5", "s9d8f7", "cookie");
        Gone("recovery code: AB12-CD34-EF56", "CD34", "recovery code");
        Gone("jwt eyJhbGciOi.eyJzdWIiOi.c2lnbmF0dXJl", "eyJzdWIiOi", "JWT");
        Gone("discord user id 123456789012345678", "123456789012345678", "Discord id");
        Gone("xuid=2535400000000001", "2535400000000001", "Xbox user id");
        Gone("account S-1-5-21-111111111-222222222-333333333-1001", "222222222", "SID");
        Gone("lobby code: QX7K2P", "QX7K2P", "lobby code");
        Gone("join ABC123", "ABC123", "join code");
        Gone("session code is WXYZ", "WXYZ", "letters-only code");
        Gone("gamertag=Sly Fox 99, ready", "Fox", "gamertag with spaces");
        Gone("server play.example.test:30120", "example", "server name");

        Kept("build          Series X 1.0.2.1 (b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93)");
        Kept("driver=\"32.0.16.2147\" nvidia=\"621.47\" version 1.2.3.4 v1.0.2.1");
        Kept("mapped at      0x7ff88cf70000 (preferred 0x140000000)");
        Kept("larp: unhandled exception 0xc0000005 at nvwgf2umx.dll+0x460b97");
        Kept("commit 2695e138 shader 9f86d081884c7d65 key=0x1a2b3c4d5e6f");
        Kept("2026-12-27T18:59:17.000995Z  INFO omega::mods: mod loaded add::face 127.0.0.1 ::1");
        Kept("endpoint {0.0.0.000} fence 18446744073709551615");

        string longLine = "token=" + new string('a', LogRedactor.MaxLine) + " Jane Roe";
        check(redactor.Redact("before\n" + longLine + "\nafter") == $"before\n{LogRedactor.LongLine}\nafter",
            "an over-long line is left out whole");
        // The redactor reads 4096 characters at a time: put a name across that boundary.
        string across = new string('.', 4092) + " Jane Roe end";
        check(redactor.Redact(across) == new string('.', 4092) + " <user> end", "a name across a read boundary");
        check(redactor.Redact("a\r\nb\r\n") == "a\nb\n", "Windows line endings");

        var temp = Directory.CreateTempSubdirectory("omega-bug-report-");
        try
        {
            string state = temp.CreateSubdirectory("state").FullName;
            void Put(string name, string text) => File.WriteAllText(Path.Combine(state, name), text);

            Put("cut.log", "first line\n" + new string('x', 200) + "\nmiddle\n" + new string('y', 200) + "\nlast line\n");
            string cut = BugReport.ReadCapped(Path.Combine(state, "cut.log"), 40, 40);
            check(cut == "first line\n" + BugReport.CutMarker + "\nlast line\n", $"a capped log keeps whole lines: '{cut}'");

            Put("game-stderr.log", "hello Jane Roe\n");
            Put("kerosene.log", "installed\n");
            Put("vise.log", "not installed\n");
            foreach (string name in new[] { "settings.json", "runner-preferences.txt", "game.dmp", "shot.png", "save.dat", "other.log" })
                Put(name, "PRIVATE");
            temp.CreateSubdirectory("state/WebView2");
            string zip = Path.Combine(temp.FullName, "report.zip");
            Dictionary<string, string> texts = new()
            {
                [BugReport.Report] = "system", [BugReport.Description] = "I am Jane Roe",
            };
            // Held open for writing, as while the game runs.
            using (new FileStream(Path.Combine(state, "game-stderr.log"), FileMode.Open, FileAccess.Write, FileShare.Read))
                BugReport.Write(zip, redactor, state, new(Kerosene: true), texts);
            using (var archive = ZipFile.OpenRead(zip))
            {
                string[] entries = archive.Entries.Select(entry => entry.FullName).Order(StringComparer.Ordinal).ToArray();
                check(entries.SequenceEqual(["description.txt", "game-stderr.log", "kerosene.log", "report.txt"]),
                    "only allowlisted files go in: " + string.Join(", ", entries));
                check(archive.Entries.All(entry =>
                {
                    using var reader = new StreamReader(entry.Open());
                    string text = reader.ReadToEnd();
                    return !text.Contains("Jane") && !text.Contains("PRIVATE");
                }), "every entry is redacted");
            }

            BugReport.Write(zip, redactor, state, new(), new Dictionary<string, string> { [BugReport.Report] = "system" }, totalBytes: 4);
            using (var archive = ZipFile.OpenRead(zip))
            {
                using var reader = new StreamReader(archive.GetEntry(BugReport.Report)!.Open());
                check(archive.Entries.Count == 1 && reader.ReadToEnd().Contains("game-stderr.log: left out"),
                    "the total size is capped and says so");
            }

            bool refused = false;
            try { BugReport.Write(zip, redactor, state, new(), new Dictionary<string, string> { ["settings.json"] = "x" }); }
            catch (ArgumentException) { refused = true; }
            check(refused, "other entry names are refused");

            string settings = BugReport.GraphicsSettings(
                new Dictionary<string, string> { ["Dlss"] = "quality", ["Folder"] = @"E:\x" },
                new Dictionary<string, string> { ["vsync"] = "on", ["discord_presence"] = "on", ["reflex"] = @"C:\x" });
            check(settings.Contains("Dlss = quality") && settings.Contains("vsync = on") && !settings.Contains("Folder")
                && !settings.Contains("discord") && !settings.Contains("reflex"), "only graphics settings are listed");
        }
        finally { temp.Delete(true); }
    }
}
