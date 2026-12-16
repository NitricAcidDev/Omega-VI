using OmegaLauncher.Web;

int failures = 0, count = 0;
void Check(bool ok, string name)
{
    count++;
    if (ok) return;
    failures++;
    Console.Error.WriteLine("FAIL: " + name);
}

// Ordering: numeric per part, not text; v-prefix ignored; pre-releases below the release.
Check(ModReleases.Compare("0.3.2", "0.3.10") < 0, "0.3.2 < 0.3.10");
Check(ModReleases.Compare("v0.3.2", "0.3.2") == 0, "v-prefix ignored");
Check(ModReleases.Compare("V1.0.0", "v0.99.99") > 0, "major wins");
Check(ModReleases.Compare("0.3.3-beta.10", "0.3.3-beta.9") > 0, "beta.10 > beta.9");
Check(ModReleases.Compare("0.3.3-beta.1", "0.3.3") < 0, "beta < release");
Check(ModReleases.Compare("0.3.3-beta.1", "0.3.2") > 0, "next beta > previous release");
Check(ModReleases.Compare("0.12.1-alpha", "0.11.1-alpha") > 0, "kerosene alpha order");
Check(ModReleases.Compare("0.1.169-l4.1.15", "0.1.169") < 0, "side build below plain");
Check(ModReleases.Compare("1.4", "1.4.0") == 0, "missing part is zero");
Check(ModReleases.Compare("a5529d4cc223b4e168de36bb1ce7b1c39410149f", "1.0.0") is null, "commit hash unorderable");
Check(ModReleases.Compare(null, "1.0.0") is null, "null unorderable");

// Update decision.
Check(ModReleases.NeedsUpdate("v0.2.8", "v0.3.2"), "VI-MP 0.2.8 -> 0.3.2");
Check(!ModReleases.NeedsUpdate("v0.3.2", "v0.3.2"), "VI-MP current");
Check(!ModReleases.NeedsUpdate("0.3.2", "v0.3.2"), "marker without v is current");
Check(!ModReleases.NeedsUpdate("v0.3.10", "v0.3.2"), "newer installed is kept");
Check(ModReleases.NeedsUpdate("0.3.2", "0.3.10"), "0.3.2 -> 0.3.10");
Check(ModReleases.NeedsUpdate(null, "1.0.0"), "no marker installs the pin");
Check(ModReleases.NeedsUpdate("abcdef", "1.0.0"), "unreadable marker takes the pin");
Check(ModReleases.NeedsUpdate("0.3.3-beta.2", "0.3.3"), "beta -> release");
Check(!ModReleases.NeedsUpdate("1.4.0", "1.3.0"), "downgrade is not an update");

// Tag patterns.
bool Matches(string id, string tag) => System.Text.RegularExpressions.Regex.IsMatch(tag, ModReleases.TagPattern(id));
Check(Matches("viMp", "v0.3.2") && !Matches("viMp", "v0.3.3-beta.10"), "VI-MP stable only");
Check(Matches("revivedMp", "v0.1.169") && !Matches("revivedMp", "v0.1.169-l4.1.15"), "ReVIvedMP plain tags only");
Check(Matches("kerosene", "v0.12.1-alpha") && !Matches("kerosene", "v0.12.1-beta"), "Kerosene alpha tags");
Check(Matches("meritline", "v1.4.0") && !Matches("meritline", "v2.0.0"), "Meritline v1 only");

// Selection from a releases API response.
const string viMpList = """
[
 {"tag_name":"v0.3.3-beta.10","prerelease":true,"draft":false},
 {"tag_name":"v0.3.3-beta.9","prerelease":true,"draft":false},
 {"tag_name":"v0.3.2","prerelease":false,"draft":false},
 {"tag_name":"v0.3.10","prerelease":false,"draft":true},
 {"tag_name":"v0.3.1","prerelease":false,"draft":false},
 {"tag_name":"v0.2.8","prerelease":false,"draft":false}
]
""";
Check(ModReleases.FromReleaseList(viMpList, ModReleases.TagPattern("viMp"), false) == "v0.3.2", "VI-MP picks v0.3.2 over betas and drafts");
const string revivedList = """
[
 {"tag_name":"v0.1.169-l4.1.15","prerelease":false,"draft":false},
 {"tag_name":"v0.1.169","prerelease":false,"draft":false},
 {"tag_name":"v0.1.149","prerelease":false,"draft":false}
]
""";
Check(ModReleases.FromReleaseList(revivedList, ModReleases.TagPattern("revivedMp"), false) == "v0.1.169", "ReVIvedMP skips the L4 side tag");
const string meritlineList = """
[{"tag_name":"v1.3.0","prerelease":true,"draft":false},{"tag_name":"v1.4.0","prerelease":true,"draft":false},{"tag_name":"v1.10.0","prerelease":false,"draft":false}]
""";
Check(ModReleases.FromReleaseList(meritlineList, ModReleases.TagPattern("meritline"), true) == "v1.10.0", "Meritline 1.10 beats 1.4");
Check(ModReleases.FromReleaseList("""[{"tag_name":"v1.4.0","prerelease":true}]""", ModReleases.TagPattern("meritline"), false) is null, "prerelease hidden when not allowed");
Check(ModReleases.FromReleaseList("""{"message":"API rate limit exceeded"}""", ModReleases.TagPattern("viMp"), false) is null, "error object gives no release");
Check(ModReleases.FromReleaseList("[]", ModReleases.TagPattern("viMp"), false) is null, "empty list");

// Atom fallback.
const string atom = """
<feed><entry><link rel="alternate" type="text/html" href="https://github.com/VI-MP/VI-MP/releases/tag/v0.3.3-beta.10"/></entry>
<entry><link rel="alternate" type="text/html" href="https://github.com/VI-MP/VI-MP/releases/tag/v0.3.2"/></entry>
<entry><link rel="alternate" type="text/html" href="https://github.com/VI-MP/VI-MP/releases/tag/v0.3.1"/></entry></feed>
""";
Check(ModReleases.FromAtomFeed(atom, ModReleases.TagPattern("viMp")) == "v0.3.2", "atom feed picks v0.3.2");
Check(ModReleases.FromAtomFeed("<feed/>", ModReleases.TagPattern("viMp")) is null, "empty feed");

// ReVIvedMP keybinds: Omega's defaults fill missing keys, move ReVIvedMP's own defaults once,
// and never touch a bind the user chose.
string fresh = RevivedLauncherToml.SeedKeys(null, firstTime: true);
Check(fresh == "voice_key = 113\n\n[keys]\nchat = 89\nplayer_list = 90\nmod_menu = 119\n", "fresh file gets F2, Y, Z, F8");
string stock = "name = \"\"\nvoice_key = 114\n\n[hosting]\nport = 7777\n\n[keys]\nchat = 84\n";
string seeded = RevivedLauncherToml.SeedKeys(stock, firstTime: true);
Check(seeded == "name = \"\"\nvoice_key = 113\n\n[hosting]\nport = 7777\n\n[keys]\nchat = 89\nplayer_list = 90\nmod_menu = 119\n", "stock defaults move to Omega's once");
Check(RevivedLauncherToml.SeedKeys(stock, firstTime: false).Contains("voice_key = 114\n") && RevivedLauncherToml.SeedKeys(stock, firstTime: false).Contains("chat = 84\n"), "after the first time F3 and T stay");
string chosen = "voice_key = 86\n[keys]\nchat = 75\nplayer_list = 80\nmod_menu = 120\n[split]\non = false\n";
Check(RevivedLauncherToml.SeedKeys(chosen, firstTime: true) == chosen, "user binds kept");
Check(RevivedLauncherToml.SeedKeys(seeded, firstTime: false) == seeded, "seeding twice changes nothing");

Console.WriteLine($"{count - failures}/{count} checks passed.");
return failures == 0 ? 0 : 1;
