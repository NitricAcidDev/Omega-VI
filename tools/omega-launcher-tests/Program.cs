using OmegaLauncher;
using OmegaLauncher.Web;

int failures = 0, count = 0;
void Check(bool ok, string name)
{
    count++;
    if (ok) return;
    failures++;
    Console.Error.WriteLine("FAIL: " + name);
}

StorageTransferTests.Run(Check);
SessionReportTests.Run(Check);
BugReportTests.Run(Check);
SaveBackupsTests.Run(Check);
ProPresetTests.Run(Check);
PicturePresetTests.Run(Check);
BenchSpotsTests.Run(Check);

Check(UpdateVersions.ReleaseIsNewer("v1.2.1", "1.2.0", "900") == true,
    "Stable detects a newer release even when the installed commit count is higher");
Check(UpdateVersions.ReleaseIsNewer("v1.2.0", "1.2.0", "900") == false &&
      UpdateVersions.ReleaseIsNewer("v1.2.0", "1.3.0", "900") == false,
    "Stable ignores equal and older releases");
Check(UpdateVersions.ReleaseIsNewer("v1.2.0", null, "658") == true &&
      UpdateVersions.ReleaseIsNewer("v658", null, "646") == true &&
      UpdateVersions.ReleaseIsNewer("v646", null, "658") == false,
    "Stable supports older build-number releases");
Check(UpdateVersions.ReleaseIsNewer("v1.3.0-nightly", "1.2.0", "900") is null,
    "Stable does not offer a nightly tag as a release");

Check(UpdateVersions.ReleaseIsNewer("v1.6.0", "1.6.0", "950", new string('a', 40), new string('b', 40)) == true,
    "Switching to Stable offers the published build when Nightly has the same version");
Check(UpdateVersions.ReleaseIsNewer("v1.6.0", "1.6.0", "950", new string('a', 40), new string('a', 40)) == false &&
      UpdateVersions.ReleaseIsNewer("v1.6.0", "1.6.0", "950", "Main", new string('a', 40)) == false,
    "Stable keeps the installed build when the published commit matches or is unspecified");

{
    var now = new DateTimeOffset(2026, 12, 22, 15, 0, 0, TimeSpan.Zero);
    bool Installs(string tag, string? installed, string? last = null) => UpdateVersions.InstallsItself(tag, installed, last, now);
    Check(Installs("v1.7.0", "1.6.0") && Installs("v1.10.0", "1.9.9"), "A newer Stable release installs by itself");
    Check(!Installs("v1.7.0", "1.7.0") && !Installs("v1.7.0", "1.7.1"), "The same or an older version never installs by itself");
    Check(!Installs("v1.7.0", null) && !Installs("v658", "0.1.646") && !Installs("nightly-" + new string('a', 40), "1.6.0"),
        "Only numbered releases over a known version install by themselves");
    Check(!Installs("v1.7.0", "1.6.0", UpdateVersions.Try("v1.7.0", now.AddHours(-23))) &&
          Installs("v1.7.0", "1.6.0", UpdateVersions.Try("v1.7.0", now.AddHours(-25))), "A failed automatic update waits a day");
    Check(Installs("v1.7.1", "1.6.0", UpdateVersions.Try("v1.7.0", now.AddHours(-1))), "A newer release does not wait for a failed one");
    Check(Installs("v1.7.0", "1.6.0", UpdateVersions.Try("v1.7.0", now.AddHours(1))) && Installs("v1.7.0", "1.6.0", "damaged"),
        "A damaged or future record does not block updates");
}

// Keep the original custom mix through a series of built-in tiers.
{
    Dictionary<string, string> custom = new() { ["scale"] = "", ["fg"] = "4x", ["rr"] = "on" };
    Dictionary<string, string> first = new() { ["scale"] = "quality", ["fg"] = "2x", ["rr"] = "on" };
    var mix = QualityRestore.Capture(null, custom, first);
    Dictionary<string, string> second = new() { ["scale"] = "balanced", ["fg"] = "2x", ["rr"] = "off" };
    var after = QualityRestore.Capture(mix, first, second);
    var restored = after.Restore(second);
    Check(restored.Count == 3 && custom.All(row => restored[row.Key] == row.Value),
        "Switching tiers keeps the original mix, including an unset row");
    second["fg"] = "off";
    second.Remove("rr");
    Check(after.Restore(second) is { Count: 1 } values && values["scale"] == "",
        "Restoring custom settings skips manual changes and rows no longer offered");
    var next = QualityRestore.Capture(after, second, first);
    Check(next.Restore(first)["fg"] == "off", "A new choice after a manual change remembers that change");
    string path = Path.GetTempFileName();
    try
    {
        File.WriteAllText(path, System.Text.Json.JsonSerializer.Serialize(after));
        Check(QualityRestore.Read(path)?.Restore(second)["scale"] == "", "Custom mix survives launcher restart");
        File.WriteAllText(path, """{"Rows":{"scale":null}}""");
        Check(QualityRestore.Read(path) is null, "Ignore invalid custom mix entries");
    }
    finally { File.Delete(path); }
}

// Shared quality presets: a file from someone else only sets what the launcher offers.
{
    Dictionary<string, PresetFile.Row> rows = new()
    {
        ["upscaler_mode"] = new("Upscaler mode", ["quality", "balanced"]),
        [PresetFile.RayTracingKey] = PresetFile.RayTracing,
    };
    PresetFile.Imported Parse(string json) => PresetFile.Parse(System.Text.Encoding.UTF8.GetBytes(json), rows);
    bool Refused(string json)
    {
        try { Parse(json); return false; }
        catch (ArgumentException) { return true; }
    }
    static string File1(string name, string graphics, string tuning = "{}") =>
        $$"""{"version":1,"name":"{{name}}","launcher":"v1","graphics":{{graphics}},"tuning":{{tuning}}}""";
    const string mode = """{"upscaler_mode":"quality"}""";

    Dictionary<string, string> savedGraphics = new()
    {
        ["upscaler_mode"] = "balanced", [PresetFile.RayTracingKey] = "off", ["gone_row"] = "1",
    };
    Dictionary<string, string> savedTuning = new()
    {
        ["OMEGA_ENV_OMEGA_RT_DENOISE"] = "1", ["OMEGA_ENV_LARP_RR_PRESET"] = "", ["OMEGA_QUALITY_PRESET"] = "abc",
    };
    var round = Parse(PresetFile.Write("Night drive", "v1", savedGraphics, savedTuning, rows));
    Check(round.Name == "Night drive" && round.LeftOut.Count == 0 &&
          round.Graphics.Count == 2 && round.Graphics["upscaler_mode"] == "balanced" && round.Graphics[PresetFile.RayTracingKey] == "off" &&
          round.Tuning.Count == 2 && round.Tuning["OMEGA_ENV_OMEGA_RT_DENOISE"] == "1" && round.Tuning["OMEGA_ENV_LARP_RR_PRESET"] == "",
        "A preset survives export and import without the keys that cannot be shared");
    Check(PresetFile.Describe(round, rows).Contains(" Upscaler mode: balanced"), "The confirm box names what the preset sets");

    Check(Refused(File1("a", mode) + new string(' ', PresetFile.MaxBytes)), "An oversized preset file is refused");
    Check(Refused(File1("a", mode).Replace("\"version\":1", "\"version\":2")) &&
          Refused(File1("a", mode).Replace("\"version\":1", "\"version\":\"1\"")) &&
          Refused("""{"name":"a","graphics":{"upscaler_mode":"quality"}}"""), "A missing or unknown format version is refused");

    var injected = Parse(File1("a", """{"upscaler_mode":"quality","LARP_MODS_DIR":"C:\\x"}""",
        """{"OMEGA_ENV_LARP_MODS_DIR":"x","OMEGA_ENV_OMEGA_SAFE_EXIT":"1"}""").Replace("\"version\":1", "\"version\":1,\"LaunchArgs\":[\"-x\"]"));
    Check(injected.Graphics.Count == 1 && injected.Tuning.Count == 0 && injected.LeftOut.Count == 4,
        "Injected environment variables, launch options and paths are dropped and listed");
    var badValues = Parse(File1("a", """{"upscaler_mode":"ultra","preview_rt":""}""",
        """{"OMEGA_ENV_OMEGA_RT_DENOISE":"1","OMEGA_ENV_LARP_RR_MIRROR_BIAS":"5"}"""));
    Check(badValues.Graphics.Count == 0 && badValues.Tuning.Count == 1 && badValues.LeftOut.Count == 3,
        "Values a row does not offer are dropped and listed");
    Check(Refused(File1("a", """{"upscaler_mode":"ultra"}""")), "A file with nothing usable is refused");
    Check(Refused(File1("a", """{"upscaler_mode":1}""")) && Refused(File1("a", mode, """{"unknown":{"deep":{}}}""")) &&
          Refused(File1("a", "[]")) && Refused("not json") && Refused("[]"), "Non-string values and broken files are refused");
    Check(Refused(File1("a", """{"upscaler_mode":"quality","upscaler_mode":"balanced"}""")) &&
          Refused(File1("a", mode).Replace("\"version\":1", "\"version\":1,\"name\":\"b\"")), "Duplicate keys are refused");

    Check(Refused(File1("", mode)) && Refused(File1("   ", mode)) && Refused(File1(new string('n', 33), mode)) &&
          Refused(File1("a\\nb", mode)) && Refused(File1("a\\u0000", mode)) && Refused(File1("a\\u202Eb", mode)) &&
          Refused(File1("\\uD800", mode)), "Hostile names are refused");
    Check(Parse(File1("<img src=x>", mode)).Name == "<img src=x>", "Markup in a name stays plain text");
    string fileName = PresetFile.FileName("..\\..\\evil: name?");
    Check(fileName.EndsWith(PresetFile.Extension) && fileName.IndexOfAny(['\\', '/', ':', '?']) < 0 && !fileName.StartsWith('.'),
        "A preset name cannot leave the chosen folder");
    Check(PresetFile.UniqueName("Quality", ["quality", "Quality (2)"]) == "Quality (3)" &&
          PresetFile.UniqueName("Mine", ["Quality"]) == "Mine", "A name clash gets a number");
    Check(PresetFile.ShareName(new string('n', 40)).Length == PresetFile.MaxName, "A long saved name is shortened for sharing");
}

// The RAM warning: only one socketed DDR module counts as single channel.
{
    static byte[] Table(params (int Size, byte Form, byte Type)[] modules)
    {
        var bytes = new List<byte>(new byte[8]);
        foreach (var (size, form, type) in modules)
        {
            var entry = new byte[0x15];
            (entry[0], entry[1], entry[0x0C], entry[0x0D], entry[0x0E], entry[0x12]) = (17, 0x15, (byte)size, (byte)(size >> 8), form, type);
            bytes.AddRange(entry);
            bytes.AddRange("DIMM 0\0\0"u8.ToArray());
        }
        return [.. bytes];
    }
    Check(MemoryModules.Single(Table((16384, 0x09, 0x22))) && MemoryModules.Single(Table((8192, 0x0D, 0x1A), (0, 0x02, 0x02))),
        "One DIMM or SODIMM module is reported, with empty slots ignored");
    Check(!MemoryModules.Single(Table((16384, 0x09, 0x22), (16384, 0x09, 0x22))) && !MemoryModules.Single(Table((16384, 0x0B, 0x23))) &&
          !MemoryModules.Single([]) && !MemoryModules.Single(new byte[12]),
        "Two modules, soldered memory and unreadable tables are not reported");
}

// Driver faults and localized device removal reasons, including split messages.
{
    const uint removed = 0x887A0005;
    const string header = "larp: host GPU failure: submission failed; device removed: ";
    const string reset = "Reset (0x887a0007)";
    const string hung = "Driver\nhung (0x887A0006); debug layer: prior message (0x887A0007)";
    Check(GpuCrashDetails.Diagnosis(removed, header + hung)?.Contains("DXGI_ERROR_DEVICE_HUNG (0x887A0006)") == true,
        "The true reason survives a split message and a different debug-layer HRESULT");
    Check(GpuCrashDetails.Diagnosis(removed, header + hung + "\n" + header + reset)?.Contains("DXGI_ERROR_DEVICE_RESET") == true,
        "The latest device removal header decides");
    foreach (string invalid in new[] { "title said: " + header + reset, header + "Unknown (0x887A0005)",
        header + "Other (0x80070005)", header + "Bad (0x887A00061)", header + reset + "; device removed: " + reset,
        header + "Other; debug layer: prior (0x887A0007)", header + "Partial\nanother header: " + reset })
        Check(GpuCrashDetails.Diagnosis(removed, invalid) is null, "Ignore unrelated or malformed removal records: " + invalid);
    Check(GpuCrashDetails.Diagnosis(removed, header + "Unknown (0x887A0042)")?.Contains("HRESULT (0x887A0042)") == true,
        "Preserve an unfamiliar DXGI code");
    const string driver = "larp: unhandled exception 0xc0000005 at nvwgf2umx.dll+";
    foreach (string site in new[] { "0x460b97", "0xfd8ab9", "0xb1722c", "0xb17200", "0x528d58" })
        Check(GpuCrashDetails.Diagnosis(0xC0000005, driver + site + " (read)")?.Contains("621.47") == true,
            "Recognize exact NVIDIA compiler site " + site);
    Check(GpuCrashDetails.Diagnosis(0x80000003, driver + "0x528d58 (read)\n" +
        "larp: unhandled exception 0x80000003 at larp-image-0123456789abcdef.dll+0x22106e0")?.Contains("621.47") == true,
        "The reporting breakpoint does not hide the fault");
    Check(GpuCrashDetails.Diagnosis(0xC0000005, driver + "0xb1722b (read)") is null &&
        GpuCrashDetails.Diagnosis(0xC0000005, "  title said: " + driver + "0xb1722c") is null,
        "A nearby present fault or quoted report is not a known compiler fault");
}

// After a graphics failure the next runs collect light GPU details, until three clean exits.
{
    string folder = Directory.CreateTempSubdirectory("omega-gpu-details-test-").FullName;
    try
    {
        var preferences = new Dictionary<string, string>();
        string? Details(string? byHand = null)
        {
            var start = new System.Diagnostics.ProcessStartInfo();
            start.Environment.Remove("LARP_D3D12_DRED");
            if (byHand is not null) start.Environment["LARP_D3D12_DRED"] = byHand;
            GpuCrashDetails.Apply(start, preferences, folder);
            return start.Environment.TryGetValue("LARP_D3D12_DRED", out var value) ? value : null;
        }
        string log = Path.Combine(folder, "game-stderr.log");
        File.WriteAllText(log, "an access violation");
        GpuCrashDetails.After(folder, 1, log);
        Check(Details() is null, "Other crashes ask for no GPU details");
        File.WriteAllText(log, "larp: host GPU failure: device removed");
        GpuCrashDetails.After(folder, 1, log);
        Check(Details() == "hw" && Details("1") == "1", "A graphics failure turns light details on, below a value set by hand");
        GpuCrashDetails.After(folder, 0, log);
        GpuCrashDetails.After(folder, unchecked((int)0xC0000005), null);
        GpuCrashDetails.After(folder, 0, log);
        Check(Details() == "hw", "Two clean runs are not enough, and another crash does not count");
        GpuCrashDetails.After(folder, 0, log);
        Check(Details() is null, "Three clean runs turn the details off");
        GpuCrashDetails.After(folder, unchecked((int)0x887A0005), null);
        preferences[GpuCrashDetails.Preference] = "0";
        Check(Details() is null && GpuCrashDetails.RunsLeft(folder) == 0, "The switch turns the details off and drops what was pending");
    }
    finally { Directory.Delete(folder, true); }
}

// The steadier sound switch leaves values set by hand alone.
{
    var start = new System.Diagnostics.ProcessStartInfo();
    start.Environment.Remove("LARP_AUDIO_MMCSS");
    start.Environment["LARP_AUDIO_BUFFER_MS"] = "200";
    RunnerEnvironment.Apply(start, new Dictionary<string, string> { ["OMEGA_STEADIER_SOUND"] = "1" });
    Check(start.Environment["LARP_AUDIO_BUFFER_MS"] == "200" && start.Environment["LARP_AUDIO_MMCSS"] == "1", "Steadier sound fills only unset values");
}

// The launcher inside a Git checkout is the developer launcher, whichever build an update put there.
{
    string root = Directory.CreateTempSubdirectory("omega-developer-test-").FullName;
    try
    {
        Check(!DeveloperLauncher.RunsFrom(null) && !DeveloperLauncher.RunsFrom(root),
            "A downloaded launcher or an unpacked source ZIP is the normal launcher");
        File.WriteAllText(Path.Combine(root, ".git"), "gitdir: elsewhere");
        Check(DeveloperLauncher.RunsFrom(root), "A launcher in a linked worktree is the developer launcher");
        File.Delete(Path.Combine(root, ".git"));
        Directory.CreateDirectory(Path.Combine(root, ".git"));
        Check(DeveloperLauncher.RunsFrom(root), "A launcher in a checkout is the developer launcher");
    }
    finally { Directory.Delete(root, true); }
}

// A loader that lives beside the runner (VISE) is there for one start and keeps the player's files.
if (OperatingSystem.IsWindows())
{
    string root = Directory.CreateTempSubdirectory("omega-loader-test-").FullName;
    string bundle = Path.Combine(root, "bundle"), user = Path.Combine(root, "user"), runner = Path.Combine(root, "runner");
    var spec = new ProxyLoaderSpec("Test", "proxy.dll", ["proxy.dll", "core.dll"], ["profiles"],
        ["plugins"], ["test.ini"], ["plugins/extra.asi"]);
    void Put(string path, string text) { Directory.CreateDirectory(Path.GetDirectoryName(path)!); File.WriteAllText(path, text); }
    try
    {
        foreach (string name in new[] { "proxy.dll", "core.dll", "test.ini", "profiles/1.json", "plugins/menu.asi", "plugins/extra.asi", "plugins/menu.ini" })
            Put(Path.Combine(bundle, name), "one");
        Directory.CreateDirectory(runner);
        Put(Path.Combine(runner, "runner.exe"), "exe");
        ProxyLoader.Seed(spec, bundle, user);
        Check(File.Exists(Path.Combine(user, "plugins", "menu.asi")) && File.Exists(Path.Combine(user, "plugins", ".disabled", "extra.asi"))
            && !File.Exists(Path.Combine(user, "plugins", "extra.asi")), "A loader's plugins are copied out, the unwanted one switched off");
        Put(Path.Combine(user, "plugins", "menu.ini"), "mine");
        Put(Path.Combine(bundle, "plugins", "menu.asi"), "two");
        ProxyLoader.Seed(spec, bundle, user);
        Check(File.ReadAllText(Path.Combine(user, "plugins", "menu.ini")) == "mine"
            && File.ReadAllText(Path.Combine(user, "plugins", "menu.asi")) == "two", "An update replaces plugins and keeps settings");

        ProxyLoader.Attach(spec, bundle, user, runner);
        Check(File.Exists(Path.Combine(runner, "proxy.dll")) && File.Exists(Path.Combine(runner, "profiles", "1.json"))
            && File.Exists(Path.Combine(runner, "plugins", "menu.asi")), "The loader is beside the runner for a start");
        Put(Path.Combine(runner, "test.ini"), "changed in game");
        Put(Path.Combine(runner, "plugins", "new.ini"), "saved in game");
        ProxyLoader.Detach(spec, user, runner);
        Check(Directory.EnumerateFileSystemEntries(runner).Select(Path.GetFileName).SequenceEqual(["runner.exe"]),
            "Afterwards the runner folder is as before");
        Check(File.ReadAllText(Path.Combine(user, "test.ini")) == "changed in game"
            && File.Exists(Path.Combine(user, "plugins", "new.ini")), "What the game changed is kept");

        Put(Path.Combine(runner, "proxy.dll"), "by hand");
        bool refused = false;
        try { ProxyLoader.Attach(spec, bundle, user, runner); } catch (IOException) { refused = true; }
        ProxyLoader.Detach(spec, user, runner);
        Check(refused && File.ReadAllText(Path.Combine(runner, "proxy.dll")) == "by hand", "A hand-made install is left alone");

        // JF Native Controls: the player's folder is one level down, and the names use "/".
        var nested = new ProxyLoaderSpec("Nested", "mods/mod.dll", ["mods/mod.dll"], [], ["mods/settings"], [], []);
        Put(Path.Combine(bundle, "mods", "mod.dll"), "dll");
        ProxyLoader.Attach(nested, bundle, user, runner);
        Put(Path.Combine(runner, "mods", "settings", "keys.ini"), "rebound");
        ProxyLoader.Detach(nested, user, runner);
        Check(File.ReadAllText(Path.Combine(user, "mods", "settings", "keys.ini")) == "rebound"
            && !File.Exists(Path.Combine(runner, "mods", "mod.dll")) && !Directory.Exists(Path.Combine(runner, "mods", "settings")),
            "A player's folder below another is linked and taken out again");
    }
    finally
    {
        ProxyLoader.Detach(spec, user, runner);
        Directory.Delete(root, true);
    }
}

// One mod's Story and Sandbox switches: off means no file a loader would open is left for that mode.
{
    string root = Directory.CreateTempSubdirectory("omega-mod-modes-").FullName;
    void Put(string path, string text) { Directory.CreateDirectory(Path.GetDirectoryName(path)!); File.WriteAllText(path, text); }
    try
    {
        string folder = Path.Combine(root, "plugins");
        var place = new ModModes.Place("custom", folder, [".asi", ".dll"], ["ViceHook.dll"]);
        Check(ModModes.List(place, null).Count == 0, "A missing mods folder has no mods");
        foreach (string name in new[] { "a.asi", "b.DLL", "handmade.asi.off", "notes.txt", "ViceHook.dll", ".disabled/aside.asi" })
            Put(Path.Combine(folder, name), name);
        string[] Loadable() => Directory.EnumerateFiles(folder).Select(path => Path.GetFileName(path)!)
            .Where(name => Path.GetExtension(name).ToLowerInvariant() is ".asi" or ".dll" && name != "ViceHook.dll").Order().ToArray();
        ModModes.Mod Find(string name, IReadOnlyDictionary<string, string>? choices) => ModModes.List(place, choices).Single(mod => mod.Name == name);

        Check(ModModes.List(place, null).Select(mod => $"{mod.Name} {mod.Story} {mod.Sandbox} {mod.Aside}").SequenceEqual(
            ["a.asi True True False", "aside.asi False False True", "b.DLL True True False", "handmade.asi False False False"]),
            "Without a choice a mod is on or off as its file is, in both modes");
        ModModes.Apply(place, null, sandbox: false);
        ModModes.Apply(place, new Dictionary<string, string> { ["custom/a.asi"] = "nonsense" }, sandbox: true);
        Check(Loadable().SequenceEqual(["a.asi", "b.DLL"]) && File.Exists(Path.Combine(folder, "handmade.asi.off")),
            "Mods nobody switched are left as they are");

        var choices = ModModes.With(null, Find("a.asi", null), sandbox: false, on: false);
        choices = ModModes.With(choices, Find("b.DLL", choices), sandbox: true, on: false);
        choices = System.Text.Json.JsonSerializer.Deserialize<Dictionary<string, string>>(System.Text.Json.JsonSerializer.Serialize(choices))!;
        ModModes.Apply(place, choices, sandbox: false);
        Check(Loadable().SequenceEqual(["b.DLL"]), "Story starts without the mod switched off for Story");
        ModModes.Apply(place, choices, sandbox: true);
        Check(Loadable().SequenceEqual(["a.asi"]), "Sandbox starts without the mod switched off for Sandbox");
        Check(Find("a.asi", choices) is { Story: false, Sandbox: true } && Find("b.DLL", choices) is { Story: true, Sandbox: false },
            "The switches show the choice, whichever mode ran last");

        // Switched on again while the game runs: nothing moves until the next start.
        choices = ModModes.With(choices, Find("b.DLL", choices), sandbox: true, on: true);
        Check(Find("b.DLL", choices) is { Story: true, Sandbox: true }, "Switching on is remembered before the file moves");
        ModModes.Apply(place, choices, sandbox: true);
        Check(Loadable().SequenceEqual(["a.asi", "b.DLL"]), "The next start loads it again");

        choices = ModModes.With(choices, Find("handmade.asi", choices), sandbox: true, on: true);
        ModModes.Apply(place, choices, sandbox: false);
        Check(!Loadable().Contains("handmade.asi"), "A mod turned on for Sandbox stays out of Story");
        ModModes.Apply(place, choices, sandbox: true);
        Check(Loadable().Contains("handmade.asi"), "and loads in Sandbox");

        // A new version dropped in over a switched-off mod.
        ModModes.Apply(place, choices, sandbox: false);
        Put(Path.Combine(folder, "a.asi"), "new");
        ModModes.Apply(place, choices, sandbox: false);
        Check(!Loadable().Contains("a.asi") && File.ReadAllText(Path.Combine(folder, "a.asi.off")) == "new",
            "A new copy of a switched-off mod stays off");

        var aside = Find("aside.asi", choices);
        ModModes.TakeBack(aside);
        choices = ModModes.With(choices, aside, sandbox: false, on: true);
        ModModes.Apply(place, choices, sandbox: true);
        Check(!Loadable().Contains("aside.asi") && Find("aside.asi", choices) is { Story: true, Sandbox: false, Aside: false },
            "A plugin VISE set aside comes back for the chosen mode only");

        if (OperatingSystem.IsWindows())
        {
            using var held = new FileStream(Path.Combine(folder, "b.DLL"), FileMode.Open, FileAccess.Read, FileShare.Read);
            var off = ModModes.With(choices, Find("b.DLL", choices), sandbox: false, on: false);
            bool refused = false;
            try { ModModes.Apply(place, off, sandbox: false); } catch (IOException) { refused = true; }
            Check(refused, "A mod that cannot be switched off stops the start");
        }

        Put(Path.Combine(folder, "linked.asi"), "..vicehook.dll..");
        Check(ModModes.NeedsViceHook(Find("linked.asi", null)) && !ModModes.NeedsViceHook(Find("b.DLL", null)),
            "Only a mod linked against ViceHook asks for it");

        // An update of VISE must not switch a plugin back on.
        var spec = new ProxyLoaderSpec("Test", "proxy.dll", ["proxy.dll"], [], ["plugins"], [], []);
        string bundle = Path.Combine(root, "bundle"), user = Path.Combine(root, "user");
        Put(Path.Combine(bundle, "plugins", "menu.asi"), "two");
        Put(Path.Combine(user, "plugins", "menu.asi.off"), "one");
        ProxyLoader.Seed(spec, bundle, user);
        Check(!File.Exists(Path.Combine(user, "plugins", "menu.asi")) &&
            File.ReadAllText(Path.Combine(user, "plugins", "menu.asi.off")) == "two", "An updated plugin that is switched off stays off");
    }
    finally { Directory.Delete(root, true); }
}

// Mods install from the scripts inside the launcher, so they work without a checkout beside it.
{
    var assembly = System.Reflection.Assembly.GetExecutingAssembly();
    string folder = Directory.CreateTempSubdirectory("omega-mod-scripts-test-").FullName;
    try
    {
        ModScripts.Unpack(assembly, folder);
        string[] installers = ["Kerosene", "KeroseneMulti", "KeroseneTrailerTest", "Meritline", "ReVivedMP", "VISE", "ViMp"];
        Check(installers.All(name => File.Exists(Path.Combine(folder, $"Install-{name}.ps1"))), "Every mod's install script is inside the launcher");
        // Everything a script loads from its own folder has to travel with it.
        var missing = Directory.EnumerateFiles(folder, "*.ps1", SearchOption.AllDirectories)
            .SelectMany(file => System.Text.RegularExpressions.Regex.Matches(File.ReadAllText(file),
                @"Join-Path \$PSScriptRoot ['""]([^'""]+)['""]").Select(match => match.Groups[1].Value))
            .Where(name => !File.Exists(Path.Combine(folder, name))).Distinct().ToArray();
        Check(missing.Length == 0, "Install scripts find the files they use: " + string.Join(", ", missing));
        string patch = Path.Combine(folder, "kerosene-patches", "254-trailer-management.patch");
        Check(File.Exists(patch) && File.ReadAllText(Path.Combine(folder, "Install-KeroseneTrailerTest.ps1"))
            .Contains(Convert.ToHexString(System.Security.Cryptography.SHA256.HashData(File.ReadAllBytes(patch)))),
            "The Kerosene patch is unpacked byte for byte");
        Check(ModScripts.Read(assembly, "Install-ViMp.ps1")?.Contains("$version = ") == true, "A script's starting release can be read");

        if (OperatingSystem.IsWindows())
        {
            (int Code, string Output, string Errors) Run(string body, string? version = null)
            {
                string script = Path.Combine(folder, "it's a test.ps1");
                File.WriteAllText(script, "param([switch]$RequireClosed, [string]$ReleaseVersion)\n" + body);
                var start = new System.Diagnostics.ProcessStartInfo("powershell.exe")
                    { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true };
                start.Environment.Remove("PSModulePath");
                start.Environment[ModScripts.ScriptVariable] = script;
                foreach (string argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass",
                    "-Command", ModScripts.Command(["-RequireClosed"], version) }) start.ArgumentList.Add(argument);
                using var process = System.Diagnostics.Process.Start(start)!;
                var errors = process.StandardError.ReadToEndAsync();
                string output = process.StandardOutput.ReadToEnd();
                process.WaitForExit();
                return (process.ExitCode, output, errors.Result);
            }
            var good = Run("\"closed=$RequireClosed version=$ReleaseVersion\"", "v1.2.3-alpha");
            Check(good.Code == 0 && good.Output.Contains("closed=True version=v1.2.3-alpha") && ModScripts.Reason(good.Errors) is null,
                "An installer gets its switches and version");
            var bad = Run("$ErrorActionPreference = 'Stop'\nthrow 'Close the game before changing the mod, then select Install again; nothing was changed on this PC by this attempt.'");
            Check(bad.Code == 1 && ModScripts.Reason(bad.Errors) ==
                "Close the game before changing the mod, then select Install again; nothing was changed on this PC by this attempt.",
                "A failed installer gives its reason in one line");
        }
    }
    finally { Directory.Delete(folder, recursive: true); }

    bool refused = false;
    try { ModScripts.Command([], "1.0'; calc; '"); } catch (ArgumentException) { refused = true; }
    Check(refused, "A version that is not one never reaches PowerShell");
    Check(ModScripts.ReleaseToInstall(null, "v0.3.6") == "v0.3.6" && ModScripts.ReleaseToInstall("v0.3.6", "v0.2.8") == "v0.3.6" &&
          ModScripts.ReleaseToInstall("v0.2.8", "v0.3.6") == "v0.3.6" && ModScripts.ReleaseToInstall("notes", null) is null &&
          ModScripts.ReleaseToInstall(null, null) is null, "Install takes the newest known release and never goes back");
}

// Stable setup uses only named downloads verified by the project's release metadata.
{
    const string runnerUrl = "https://github.com/NitricAcidDev/Omega-VI/releases/download/v1.5.0/Omega-Runner-NG.zip";
    string hash = new('a', 64);
    string Payload(string url, string digest, bool prerelease = false) =>
        System.Text.Json.JsonSerializer.Serialize(new
        {
            tag_name = "v1.5.0", draft = false, prerelease,
            assets = new[] { new { name = StandaloneRelease.RunnerAsset, browser_download_url = url, digest, size = 100 } },
        });
    using var published = System.Text.Json.JsonDocument.Parse(Payload(runnerUrl, "sha256:" + hash));
    var release = StandaloneRelease.Read(published.RootElement);
    Check(release.Tag == "v1.5.0" && release.Runner?.Digest == hash, "Standalone setup selects the verified runner from the chosen Stable release");
    using var old = System.Text.Json.JsonDocument.Parse(Payload(runnerUrl, ""));
    Check(StandaloneRelease.Read(old.RootElement).Runner is null, "Standalone setup falls back to source when an old release has no verified package");
    foreach (var fixture in new[]
    {
        Payload(runnerUrl.Replace("github.com", "example.org"), "sha256:" + hash),
        Payload(runnerUrl.Replace("v1.5.0", "v1.5.1"), "sha256:" + hash),
        Payload(runnerUrl, "sha256:" + hash, prerelease: true),
    })
    {
        using var invalid = System.Text.Json.JsonDocument.Parse(fixture);
        bool rejected = false;
        try { StandaloneRelease.Read(invalid.RootElement); }
        catch (InvalidDataException) { rejected = true; }
        Check(rejected, "Standalone setup rejects foreign URLs, a mismatched release, or a prerelease");
    }
}

{
    string commit = new('b', 40);
    string tag = "nightly-" + commit;
    string asset = StandaloneRelease.RunnerAsset;
    string Payload(string revision, bool draft, bool prerelease) =>
        System.Text.Json.JsonSerializer.Serialize(new
        {
            tag_name = tag, target_commitish = revision, draft, prerelease,
            assets = new[] { new { name = asset,
                browser_download_url = $"https://github.com/NitricAcidDev/Omega-VI/releases/download/{tag}/{asset}",
                digest = "sha256:" + new string('a', 64), size = 100 } },
        });
    using var ready = System.Text.Json.JsonDocument.Parse(Payload(commit, draft: false, prerelease: true));
    Check(StandaloneRelease.Read(ready.RootElement, tag).Runner is not null,
        "Nightly accepts a published package for its exact commit");
    using var named = System.Text.Json.JsonDocument.Parse(
        Payload(commit, draft: false, prerelease: true).Insert(1, "\"name\":\"Nightly v1035 (bbbbbbb) · 23 Dec 2026\","));
    Check(StandaloneRelease.Read(named.RootElement, tag).Build == 1035 &&
          StandaloneRelease.Read(ready.RootElement, tag).Build is null,
        "the Nightly number is read from the release title");
    Check(StandaloneRelease.IsNightlyTag(tag) && !StandaloneRelease.IsNightlyTag(tag[..^1]),
        "Nightly requires a complete commit identifier");
    foreach (var (payload, requested) in new[]
    {
        (Payload(commit, draft: true, prerelease: true), tag),
        (Payload(commit, draft: false, prerelease: false), tag),
        (Payload(new string('c', 40), draft: false, prerelease: true), tag),
        (Payload(commit, draft: false, prerelease: true), "nightly-" + new string('c', 40)),
    })
    {
        using var invalid = System.Text.Json.JsonDocument.Parse(payload);
        bool rejected = false;
        try { StandaloneRelease.Read(invalid.RootElement, requested); }
        catch (InvalidDataException) { rejected = true; }
        Check(rejected, "Nightly rejects a draft, Stable release, wrong commit, or wrong tag");
    }
}

{
    const string tag = "v1.6.0";
    string url = $"/{StandaloneRelease.Repository}/releases/download/{tag}/{StandaloneRelease.RunnerAsset}";
    string digest = new('a', 64);
    string row = $"""<li><a href="{url}">Runner</a><clipboard-copy value="sha256:{digest}"></clipboard-copy></li>""";
    var release = StandaloneRelease.ReadWebAssets(tag, row);
    Check(release.Runner?.Digest == digest && release.Runner.Url.AbsoluteUri == "https://github.com" + url,
        "Stable web fallback selects the expected asset and its published digest");
    Check(StandaloneRelease.ReadWebAssets(tag, row.Replace(url, "/other/project/download/runner.zip")).Runner is null,
        "Stable web fallback ignores assets from other repositories");
    bool repeated = false;
    try { StandaloneRelease.ReadWebAssets(tag, row + row); }
    catch (InvalidDataException) { repeated = true; }
    Check(repeated, "Stable web fallback rejects duplicate assets");

    // GitHub escapes the plus sign in the API's download address and leaves it as it is on the release page.
    const string downloads = "/" + StandaloneRelease.Repository + "/releases/download/" + tag + "/";
    foreach (var (name, api, page) in new[]
    {
        ("Omega-Launcher+Runner.zip", "Omega-Launcher%2BRunner.zip", "Omega-Launcher+Runner.zip"),
        ("Launcher+Runner.zip", "Launcher%2BRunner.zip", "Launcher+Runner.zip"),
        ("Omega-VI-Windows-x64.zip", "Omega-VI-Windows-x64.zip", "Omega-VI-Windows-x64.zip"),
    })
    {
        using var listed = System.Text.Json.JsonDocument.Parse(System.Text.Json.JsonSerializer.Serialize(new
        {
            tag_name = tag, draft = false, prerelease = false,
            assets = new[] { new { name, browser_download_url = "https://github.com" + downloads + api, digest = "sha256:" + digest, size = 100 } },
        }));
        Check(StandaloneRelease.Read(listed.RootElement).Bundle?.Digest == digest, $"Setup finds the {name} bundle through the API");
        Check(StandaloneRelease.ReadWebAssets(tag, row.Replace(url, downloads + page)).Bundle?.Digest == digest,
            $"Setup finds the {name} bundle on the release page");
    }
}

{
    // The start of git's ref list, as GitHub sends it.
    string sha = new('a', 40), other = new('b', 40);
    Check(StandaloneRelease.ReadMainCommit($"001e# service=git-upload-pack\n00000159{other} HEAD\0symref=HEAD:refs/heads/Main\n003d{sha} refs/heads/Main\n0041{other} refs/heads/Main-old\n0000") == sha,
        "Main commit is read from git's ref list");
    bool missing = false;
    try { StandaloneRelease.ReadMainCommit("<html></html>"); }
    catch (InvalidDataException) { missing = true; }
    Check(missing, "A reply without a Main ref is rejected");

    string tag = "nightly-" + sha;
    string url = $"/{StandaloneRelease.Repository}/releases/download/{tag}/{StandaloneRelease.RunnerAsset}";
    string row = $"""<li><a href="{url}">Runner</a><clipboard-copy value="sha256:{new string('c', 64)}"></clipboard-copy></li>""";
    Check(StandaloneRelease.ReadWebAssets(tag, row).Runner is not null, "Nightly assets are read from the release page");
}

// Only the display choice may pass through a monitor device path.
{
    var start = new System.Diagnostics.ProcessStartInfo("runner.exe");
    foreach (var display in new[] { "primary", @"\\.\DISPLAY2", @"\\?\DISPLAY#ABC#123" })
    {
        RunnerEnvironment.Apply(start, new Dictionary<string, string> {
            ["OMEGA_GAME_DISPLAY"] = display, ["OMEGA_ENV_LARP_WINDOW_MEMORY"] = "1",
        });
        Check(start.Environment["LARP_DISPLAY"] == display && start.Environment["LARP_WINDOW_MEMORY"] == "1",
            "Explicit game display and window memory reach the runner");
    }
    foreach (var display in new[] { "", @"\\.\DISPLAY", @"\\.\DISPLAY1X", @"C:\folder", "\\\\?\\DISPLAY#A\nB", @"\\?\DISPLAY#" + new string('x', 120) })
    {
        start.Environment["LARP_DISPLAY"] = "primary";
        RunnerEnvironment.Apply(start, new Dictionary<string, string> {
            ["OMEGA_GAME_DISPLAY"] = display, ["OMEGA_ENV_LARP_WINDOW_MEMORY"] = "",
        });
        Check(!start.Environment.ContainsKey("LARP_DISPLAY") && !start.Environment.ContainsKey("LARP_WINDOW_MEMORY"),
            "Automatic or invalid game display clears an inherited override");
    }
}

// Auto follows the game display, including the exact ratio and height cutoffs.
{
    foreach (var (width, height, expected) in new[]
    {
        (1920, 1080, ""), (1920, 1200, ""), (2160, 1440, ""), (1600, 1200, ""),
        (0, 1080, ""), (3440, 0, ""), (-2200, -1000, ""), (2199, 1000, ""),
        (2200, 1000, "2560x1080"), (3399, 1000, "2560x1080"), (3400, 1000, "3840x1080"),
        (3440, 1439, "2560x1080"), (3440, 1440, "3440x1440"), (3840, 1599, "3440x1440"),
        (3840, 1600, "3840x1600"), (5120, 2159, "3840x1600"), (5120, 2160, "5120x2160"),
        (5120, 1439, "3840x1080"), (5120, 1440, "5120x1440"), (7680, 2160, "5120x1440"),
    })
        Check(RunnerEnvironment.WideOutput((width, height)) == expected, $"Auto output for {width}x{height}");
    Check(RunnerEnvironment.WideOutput(null) == "", "No output override for an unknown monitor");
    string[] sizes = ["1920x1080", "3440x1440", "5120x1440"];
    Check(RunnerEnvironment.OutputResolution("", sizes, true, () => (3440, 1440)) == "3440x1440",
        "Auto uses a wide size offered by the active runner");
    Check(RunnerEnvironment.OutputResolution("", sizes, true, () => (3840, 1600)) == "",
        "Auto never sends a size missing from the active runner");
    Check(RunnerEnvironment.OutputResolution("1920x1080", sizes, true, () => (5120, 1440)) == "1920x1080",
        "An explicit 16:9 size wins on a wide screen");
    Check(RunnerEnvironment.OutputResolution("", sizes, false, () => (3440, 1440)) == "" &&
          RunnerEnvironment.OutputResolution("3440x1440", sizes, false, () => (5120, 1440)) == "3440x1440",
        "With Fill wide screens off the picker passes through unchanged");
    Check(RunnerEnvironment.OutputResolution("", sizes, true, () => (3440, 1440), benchmark: true) == "" &&
          RunnerEnvironment.OutputResolution("1920x1080", sizes, true, () => (3440, 1440), benchmark: true) == "1920x1080",
        "Benchmarks keep both Auto and explicit sizes even with Fill wide screens on");
}
// The MFG switch names the runner's unlocker only when it is on and the file is there.
var mfgSlot = Directory.CreateTempSubdirectory("omega-mfg-").FullName;
var mfgStart = new System.Diagnostics.ProcessStartInfo("runner.exe");
mfgStart.Environment["LARP_MFG_UNLOCKER"] = "inherited";
var mfgOn = new Dictionary<string, string> { [MfgUnlock.Key] = "1" };
MfgUnlock.Apply(mfgStart, mfgSlot, mfgOn);
Check(!mfgStart.Environment.ContainsKey("LARP_MFG_UNLOCKER"), "MFG switch without the file sets nothing");
Directory.CreateDirectory(Path.Combine(mfgSlot, "mfg"));
File.WriteAllText(Path.Combine(mfgSlot, "mfg", "MFGUnlocker.dll"), "");
MfgUnlock.Apply(mfgStart, mfgSlot, mfgOn);
Check(mfgStart.Environment["LARP_MFG_UNLOCKER"] == Path.Combine(mfgSlot, "mfg", "MFGUnlocker.dll"), "MFG switch on names the unlocker");
MfgUnlock.Apply(mfgStart, mfgSlot, new Dictionary<string, string>());
Check(!mfgStart.Environment.ContainsKey("LARP_MFG_UNLOCKER"), "MFG switch is off by default");
Directory.Delete(mfgSlot, true);

// Runner environment settings follow the launcher's explicit choices without leaking unsafe names.
var runnerStart = new System.Diagnostics.ProcessStartInfo("runner.exe");
runnerStart.Environment["LARP_PINGPONG_EXCHANGE"] = "0";
runnerStart.Environment["OMEGA_TEST_UNTOUCHED"] = "keep";
runnerStart.Environment["PATH"] = "sentinel";
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string>
{
    ["OMEGA_ENV_OMEGA_RT_DENOISE"] = "0",
    ["OMEGA_ENV_OMEGA_SHADOW_FAST_HASH"] = "0",
    ["OMEGA_ENV_LARP_PINGPONG_EXCHANGE"] = "",
    ["OMEGA_ENV_LARP_bad"] = "1",
    ["OMEGA_ENV_PATH"] = "bad",
    ["OMEGA_ENV_OMEGA_BAD_VALUE"] = "one;two",
});
Check(runnerStart.Environment["OMEGA_RT_DENOISE"] == "0" && runnerStart.Environment["OMEGA_SHADOW_FAST_HASH"] == "0",
      "Runner environment forwards reflection and performance switches");
Check(runnerStart.Environment["OMEGA_SAFE_EXIT"] == "0" && runnerStart.Environment["OMEGA_SIMULATION_STEP"] == "0",
    "SafeExit stays off and the simulation option defaults to off");
foreach (string key in ReflectionTuning.Keys)
{
    Check(ReflectionTuning.Current(key, null) == "0", "Reflection tuning is off for a new profile: " + key);
    Check(ReflectionTuning.Saved(key, "") == "1" && ReflectionTuning.Saved(key, "0") == "0" &&
        ReflectionTuning.Saved(key, "1") == "1", "Reflection tuning keeps saved choices: " + key);
}
Check(ReflectionTuning.Saved("OMEGA_ENV_OMEGA_GI_MEDIUM", "") == "" && ReflectionTuning.Current("OMEGA_ENV_OMEGA_GI_MEDIUM", null) == "", "Other graphics switches keep their meaning of empty");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> { ["OMEGA_ENV_OMEGA_SAFE_EXIT"] = "1" });
Check(runnerStart.Environment["OMEGA_SAFE_EXIT"] == "0", "A SafeExit choice saved by an older launcher no longer loads it");
Check(!runnerStart.Environment.ContainsKey("LARP_PINGPONG_EXCHANGE"),
      "Runner default clears an inherited override");
Check(!runnerStart.Environment.ContainsKey("LARP_bad") && !runnerStart.Environment.ContainsKey("OMEGA_BAD_VALUE") &&
      runnerStart.Environment["OMEGA_TEST_UNTOUCHED"] == "keep" && runnerStart.Environment["PATH"] == "sentinel",
      "Runner environment rejects unsafe settings and preserves unrelated values");

RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string>
{
    ["OMEGA_ENV_LARP_GAME_LANGUAGE"] = "es-MX",
    ["OMEGA_ENV_LARP_WEATHER_FIX"] = "1",
    ["OMEGA_ENV_LARP_RAIN_FIX"] = "0",
});
Check(runnerStart.Environment["LARP_GAME_LANGUAGE"] == "es-MX" &&
    runnerStart.Environment["LARP_WEATHER_FIX"] == "1" && runnerStart.Environment["LARP_RAIN_FIX"] == "0",
    "Game settings forward the selected locale and both weather switches");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> { ["OMEGA_ENV_LARP_GAME_LANGUAGE"] = "" });
Check(!runnerStart.Environment.ContainsKey("LARP_GAME_LANGUAGE") && runnerStart.Environment["LARP_RAIN_FIX"] == "0",
    "System default clears the game locale and keeps independent weather settings");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> {
    ["OMEGA_OWN_DLC_1"] = "1", ["OMEGA_OWN_DLC_2"] = "1" });
Check(runnerStart.Environment["LARP_OWNED"] == "9PN4LLBR8RCH,9PLVSSH8849X", "Owned content forwards both store IDs");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> {
    ["OMEGA_OWN_DLC_1"] = "", ["OMEGA_OWN_DLC_2"] = "1" });
Check(runnerStart.Environment["LARP_OWNED"] == "9PLVSSH8849X", "Owned content forwards only the selected pack");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> {
    ["OMEGA_OWN_ULTIMATE_EDITION"] = "1", ["OMEGA_OWN_VICE_CITY_PACK"] = "1" });
Check(runnerStart.Environment["LARP_OWNED"] == "9PN4LLBR8RCH,9PLVSSH8849X",
    "Saved own DLC 1 and own DLC 2 still read the old keys");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string>());
Check(runnerStart.Environment["LARP_OWNED"] == "9PN4LLBR8RCH,9PLVSSH8849X",
    "A new install turns DLC 1 and DLC 2 on");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> {
    ["OMEGA_OWN_DLC_1"] = "", ["OMEGA_OWN_DLC_2"] = "" });
Check(!runnerStart.Environment.ContainsKey("LARP_OWNED"),
    "A saved off value keeps DLC 1 and DLC 2 off");
RunnerEnvironment.Apply(runnerStart, new Dictionary<string, string> {
    ["OMEGA_OWN_ULTIMATE_EDITION"] = "", ["OMEGA_OWN_VICE_CITY_PACK"] = "" });
Check(!runnerStart.Environment.ContainsKey("LARP_OWNED"),
    "A saved off value on an older key stays off");
Check(GameDlc.OwnsDlc1(new Dictionary<string, string>()) && GameDlc.OwnsDlc2(new Dictionary<string, string>()),
    "Unset owned-content switches are on");
Check(!GameDlc.OwnsDlc1(new Dictionary<string, string> { ["OMEGA_OWN_DLC_1"] = "" }) &&
    !GameDlc.OwnsDlc2(new Dictionary<string, string> { ["OMEGA_OWN_DLC_2"] = "0" }),
    "A saved off owned-content switch stays off");
{
    string root = Directory.CreateTempSubdirectory("omega-dlc-").FullName;
    string? previousState = Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE");
    Environment.SetEnvironmentVariable("OMEGA_LAUNCHER_STATE", root);
    try
    {
        string game = Directory.CreateDirectory(Path.Combine(root, "game")).FullName;
        File.WriteAllText(Path.Combine(game, "MicrosoftGame.config"), "<Game><StoreId>9P3H4968GRSM</StoreId></Game>");
        var unknown = GameDlc.Find(game);
        Check(!unknown.Known && unknown.ShowSpecialEdition && unknown.ShowBonusPack,
            "DLC search falls back to DLC 1 and DLC 2 when the files do not name a pack");
        Check(unknown.SpecialEditionLabel == "DLC 1" && unknown.BonusPackLabel == "DLC 2",
            "Unreadable pack names keep the DLC 1 and DLC 2 fallback labels");
        Check(GameDlc.SpecialEditionLabel == "DLC 1" && GameDlc.BonusPackLabel == "DLC 2",
            "Fallback labels are DLC 1 and DLC 2");

        File.WriteAllText(Path.Combine(game, "MicrosoftGame.config"),
            "<Game><StoreId>9P3H4968GRSM</StoreId><ShellVisuals DefaultDisplayName=\"Base Game Title\"/></Game>");
        var namedBase = GameDlc.Find(game);
        Check(namedBase.SpecialEditionLabel == "DLC 1" && namedBase.BonusPackLabel == "DLC 2",
            "The base game display name is not used as a DLC label");

        string firstName = "Pack " + Guid.NewGuid().ToString("N")[..8];
        string secondName = "Pack " + Guid.NewGuid().ToString("N")[..8];
        string special = Directory.CreateDirectory(Path.Combine(root, "AddonPack")).FullName;
        File.WriteAllText(Path.Combine(special, "MicrosoftGame.config"),
            "<Game><StoreId>9PN4LLBR8RCH</StoreId><ShellVisuals DefaultDisplayName=\"" + firstName + "\"/></Game>");
        var onlySpecial = GameDlc.Find(game);
        Check(onlySpecial.Known && onlySpecial.ShowSpecialEdition && !onlySpecial.ShowBonusPack,
            "The first pack beside the game shows its label and hides DLC 2");
        Check(onlySpecial.SpecialEditionLabel == firstName && onlySpecial.BonusPackLabel == "DLC 2",
            "The first pack label comes from MicrosoftGame.config DefaultDisplayName");

        string bonus = Directory.CreateDirectory(Path.Combine(game, "DayOneContent")).FullName;
        File.WriteAllText(Path.Combine(bonus, "AppxManifest.xml"),
            "<Package><Identity Name=\"DayOneContent\"/><Properties><DisplayName>" + secondName + "</DisplayName></Properties></Package>");
        var both = GameDlc.Find(game);
        Check(both.Known && both.ShowSpecialEdition && both.ShowBonusPack,
            "The second pack files show the second pack label");
        Check(both.SpecialEditionLabel == firstName && both.BonusPackLabel == secondName,
            "The second pack label comes from the package manifest DisplayName");

        File.WriteAllText(Path.Combine(bonus, "AppxManifest.xml"),
            "<Package><Identity Name=\"DayOneContent\"/><Properties><DisplayName>ms-resource:PackName</DisplayName></Properties></Package>");
        File.WriteAllText(Path.Combine(bonus, "store.txt"), "9PLVSSH8849X");
        var resourceName = GameDlc.Find(game);
        Check(resourceName.BonusPackLabel == "DLC 2",
            "A localized ms-resource name falls back to DLC 2");

        string localFirst = "Local " + Guid.NewGuid().ToString("N")[..8];
        string localSecond = "Local " + Guid.NewGuid().ToString("N")[..8];
        File.WriteAllText(Path.Combine(root, GameDlc.LocalNamesFileName),
            "DLC 1=" + localFirst + "\nDLC 2=" + localSecond + "\n");
        var localNames = GameDlc.Find(game);
        Check(localNames.SpecialEditionLabel == firstName && localNames.BonusPackLabel == localSecond,
            "A local names file fills a pack label the manifests do not give");

        Directory.Delete(special, true);
        var onlyBonus = GameDlc.Find(game);
        Check(onlyBonus.Known && !onlyBonus.ShowSpecialEdition && onlyBonus.ShowBonusPack,
            "A missing first pack hides the first pack label");
        Check(onlyBonus.BonusPackLabel == localSecond,
            "A pack with no readable display name uses the local names file");

        File.Delete(Path.Combine(root, GameDlc.LocalNamesFileName));
        onlyBonus = GameDlc.Find(game);
        Check(onlyBonus.BonusPackLabel == "DLC 2",
            "A pack with no readable display name falls back to DLC 2");

        var launch = GameDlc.ForLaunch(new Dictionary<string, string>
        {
            ["OMEGA_OWN_DLC_1"] = "1",
            ["OMEGA_OWN_DLC_2"] = "1",
        }, onlyBonus);
        RunnerEnvironment.Apply(runnerStart, launch);
        Check(runnerStart.Environment["LARP_OWNED"] == "9PLVSSH8849X",
            "Launch forwards only the pack the game files still carry");
        RunnerEnvironment.Apply(runnerStart, GameDlc.ForLaunch(new Dictionary<string, string>
        {
            ["OMEGA_OWN_ULTIMATE_EDITION"] = "1",
            ["OMEGA_OWN_VICE_CITY_PACK"] = "1",
        }, unknown));
        Check(runnerStart.Environment["LARP_OWNED"] == "9PN4LLBR8RCH,9PLVSSH8849X",
            "Unknown DLC keeps the saved ownership switches");
        Check(GameDlc.Find(null).ShowSpecialEdition && GameDlc.Find(Path.Combine(root, "missing")).ShowBonusPack,
            "No game folder keeps the DLC 1 and DLC 2 fallback labels");
        Check(GameDlc.Find(null).SpecialEditionLabel == "DLC 1" && GameDlc.Find(null).BonusPackLabel == "DLC 2",
            "No game folder uses the DLC 1 and DLC 2 fallback labels");
    }
    finally
    {
        Environment.SetEnvironmentVariable("OMEGA_LAUNCHER_STATE", previousState);
        Directory.Delete(root, true);
    }
}

// The graphics test scenes (TestScenes.cs).
{
    string slot = Directory.CreateTempSubdirectory("omega-scenes-").FullName;
    try
    {
        string scenes = Directory.CreateDirectory(Path.Combine(slot, "test-scenes", "scenes")).FullName;
        File.WriteAllText(Path.Combine(scenes, "glass.txt"), "# a = b\nname = Glass panes\nabout = See = through\nprop = a ; 1, 2, 3\n");
        Check(TestScenes.List(slot).Length == 0 && TestScenes.List(null).Length == 0, "no test scenes without their plugin");
        File.WriteAllText(Path.Combine(slot, "test-scenes", TestScenes.Plugin), "plugin");
        Check(TestScenes.List(slot) is [("glass", "Glass panes", "See = through")], "a test scene is listed by its file's name");
        string mods = Path.Combine(slot, "mods"), off = Path.Combine(slot, "ViceHook.dll.off");
        bool refused = false;
        try { TestScenes.Prepare(slot, mods, [off]); } catch (IOException) { refused = true; }
        File.WriteAllText(off, "host");
        TestScenes.Prepare(slot, mods, [Path.Combine(slot, "ViceHook.dll"), off]);
        Check(refused && File.ReadAllText(Path.Combine(mods, TestScenes.Host)) == "host" && File.Exists(off) &&
            File.Exists(Path.Combine(mods, TestScenes.Plugin)), "a scene copies a ViceHook that is switched off and leaves it so");
        string status = Path.Combine(slot, "status.txt");
        File.WriteAllText(status, "state = ready\nplaced = 9\n");
        var asked = new System.Diagnostics.ProcessStartInfo();
        asked.Environment["OMEGA_TEST_SCENE_BENCH"] = "1";
        asked.Environment["VIRAGE_AUTO"] = "1";
        VirageRun.PrepareBenchmark(asked);
        TestScenes.Ask(asked, slot, "glass", status);
        Check(asked.Environment["OMEGA_TEST_SCENE"] == "glass" && asked.Environment["OMEGA_TEST_SCENE_BENCH"] == "0" &&
            asked.Environment["OMEGA_SINGLE_MODE"] == "sandbox" && asked.Environment["OMEGA_SINGLE_DIRECT"] == "1" &&
            asked.Environment["OMEGA_START_MENU"] == "0" && !asked.Environment.ContainsKey("VIRAGE_AUTO"),
            "the Sandbox scene uses the plugin's camera without VIrage");
        Check(asked.Environment["OMEGA_TEST_SCENE_STATUS"] == status && !File.Exists(status), "an earlier status does not count");
        File.WriteAllText(status, "state = ready\nscene = glass\nplaced = 9\nmissing = a|b\n");
        Check(TestScenes.ReadStatus(status, "glass") == ("ready", null), "a scene with a missing prop still counts");
        Check(TestScenes.ReadStatus(status, "chrome").Problem is not null, "a different scene does not count");
        File.WriteAllText(status, "state = placing\nplaced = 0\n");
        Check(TestScenes.ReadStatus(status, "glass") == ("placing", null), "shots wait for placement");
        File.WriteAllText(status, "state = ready\nscene = glass\nplaced = 0\n");
        Check(TestScenes.ReadStatus(status, "glass").Problem is not null, "a scene with nothing in it is no result");
        File.WriteAllText(status, "state = failed\nreason = no camera\n");
        Check(TestScenes.ReadStatus(status, "glass").Problem == "no camera", "a plugin failure stops the wait");

        var meter = new TestScenes.Meter();
        meter.Add("INFO larp_gpu::host: 60.0 fps, 16.7 ms/frame (loading), 47 draws/frame", false);
        Check(meter.AtPicker && meter.Samples == 0, "the picker is visible but not timed");
        meter.Add("INFO larp_gpu::host: 40.0 fps, 25.0 ms/frame (world), 2000 draws/frame", false);
        meter.Add("INFO larp_gpu::host: 60.0 fps, 16.7 ms/frame (fade), 47 draws/frame", false);
        Check(!meter.AtPicker, "no more Enter presses once the world has loaded");
        meter.Add("INFO larp_gpu::host: times between presents over 40 frames: shortest 16.0 ms", true);
        meter.Add("INFO larp_gpu::host: 40.0 fps, 25.0 ms/frame (5.0 ms preparing: copies 0.1 ms 0.2 MB), 2134 draws/frame; dropped per frame: 0", true);
        meter.Add("INFO larp_gpu::host: 50.0 fps, 20.0 ms/frame (on the GPU), 2000 draws/frame", true);
        Check(meter.Samples == 2 && meter.AverageFps == 45 && meter.AverageMs == 22.5,
            "scene averages use just the runner's frame reports after ready");
    }
    finally { Directory.Delete(slot, recursive: true); }
}

// The Benchmark page's runs (Web/VirageRun.cs).
{
    var bench = new System.Diagnostics.ProcessStartInfo();
    foreach (var (name, value) in new[] { ("OMEGA_CUSTOM_MODS_DIR", "x"), ("OMEGA_NATIVE_BINDS", "1"), ("LARP_NO_MODS", "1"),
        ("LARP_FRAME_GENERATION", "2x"), ("LARP_XESS_FG", "2"), ("VIRAGE_OUTPUT", "x"), ("BENCHFLIGHT_RUNS", "9"),
        ("LARP_MODS_DIR", "player"), ("LARP_DATA_DIR", "player"), ("OMEGA_GRAPHICS_FILE", "player"), ("LARP_RT", "hardware") })
        bench.Environment[name] = value;
    VirageRun.Apply(bench, "routes/city_60s.flight", 3, true, "Omega test", "mods", "data", "graphics", "run");
    Check(!new[] { "OMEGA_CUSTOM_MODS_DIR", "OMEGA_NATIVE_BINDS", "LARP_NO_MODS", "LARP_FRAME_GENERATION", "LARP_XESS_FG",
            "VIRAGE_OUTPUT", "BENCHFLIGHT_RUNS" }.Any(bench.Environment.ContainsKey) &&
        bench.Environment["LARP_MODS_DIR"] == "mods" && bench.Environment["LARP_MODS_DIR_ONLY"] == "1" &&
        bench.Environment["OMEGA_EXCLUSIVE_MODS"] == "1", "a benchmark loads VIrage and no other mod");
    Check(bench.Environment["LARP_DATA_DIR"] == "data" && bench.Environment["OMEGA_GRAPHICS_FILE"] == "graphics" &&
        bench.Environment["LARP_RT"] == "hardware", "a benchmark leaves the player's saves and settings file alone");
    Check(bench.Environment["VIRAGE_AUTO"] == "1" && bench.Environment["VIRAGE_EXIT"] == "1" &&
        bench.Environment["VIRAGE_RUNS"] == "3" && bench.Environment["VIRAGE_WARMUP_RUNS"] == "1" &&
        bench.Environment["VIRAGE_SERIES_DIR"] == Path.Combine("run", "series"), "a benchmark starts, repeats and ends by itself");
    Check(VirageRun.GraphicsChanges(false).SequenceEqual([("frame_generation", "off")]) &&
        VirageRun.GraphicsChanges(true).Contains(("frame_rate", "uncapped")), "generated frames are never measured");

    var x = VirageRun.Boards[0];
    var s = VirageRun.Boards[1];
    var pins = VirageRun.PortWatchChanges(x, true, "fsr", ["shadow_quality", "rt_local_shadows"]).ToDictionary(p => p.Key, p => p.Value);
    Check(pins["upscaler"] == "dlss" && pins["upscaler_mode"] == "quality" && pins["ray_reconstruction"] == "on" &&
        pins["raw_reflections"] == "on" && pins["shadow_quality"] == "" && pins["motion_blur"] == "off" &&
        pins["rt_directional_shadows"] == "low" && pins["rt_local_shadows"] == "low",
        "PortWatch Series X is DLSS Quality with Low ray-traced shadows and no motion blur");
    var other = VirageRun.PortWatchChanges(s, false, "xess", []).ToDictionary(p => p.Key, p => p.Value);
    Check(other["upscaler"] == "xess" && other["upscaler_mode"] == "ultra quality" && other["raw_reflections"] == "off" &&
        other["rt_directional_shadows"] == "low" && other["rt_local_shadows"] == "low",
        "PortWatch Series S keeps XeSS on Ultra Quality, with Low ray-traced shadows");
    bench.Environment["LARP_UPSCALER_SCALE"] = "0.5";
    bench.Environment["LARP_DLSS_PRESET"] = "m";
    VirageRun.ApplyPortWatch(bench, x, portWatch: true, shortRun: false);
    Check(bench.Environment["LARP_RESOLUTION"] == "3840x2160" && bench.Environment["LARP_RT"] == "hardware" &&
        !bench.Environment.ContainsKey("LARP_UPSCALER_SCALE") && bench.Environment["LARP_DLSS_PRESET"] == "k" &&
        bench.Environment["VIRAGE_PRESET"] == "portwatch-series-x",
        "PortWatch output, preset and Quality win over launch variables");
    VirageRun.ApplyPortWatch(bench, s, portWatch: true, shortRun: true);
    Check(bench.Environment["VIRAGE_PRESET"] == "portwatch-short-series-s", "a short run is VIrage's own short preset");
    Check(bench.Environment["LARP_RESOLUTION"] == "1920x1080" && bench.Environment["OMEGA_SUN_LOW_UP"] == "0" &&
        bench.Environment["OMEGA_SUN_SHADOWS"] == "0" && bench.Environment["OMEGA_LIVE_SWITCHES"] == "0" &&
        bench.Environment["OMEGA_PLAY_TEST"] == "0", "nothing raises Series S shadows or switches during the run");
    var tools = new DirectoryInfo(AppContext.BaseDirectory);
    while (tools is not null && !File.Exists(Path.Combine(tools.FullName, "omega-launcher", "ui", "index.html")))
        tools = tools.Parent;
    string page = File.ReadAllText(Path.Combine(tools!.FullName, "omega-launcher", "ui", "index.html"));
    Check(page.Contains("<div class=\"card setup-card\" id=\"setupRunner\">"), "Setup & Updates shows the runner card");
    string install = ModScripts.Read(typeof(VirageRun).Assembly, "Install-VIrage.ps1") ?? "";
    Check(install.Contains("$releases/latest") && install.Contains($"$minimumVersion = '{VirageRun.MinimumVersion}'") &&
        install.Contains("SHA256SUMS") && !install.Contains("api.github.com") && !install.Contains("$sha256 = '"),
        "VIrage is the newest release, found without the rate-limited API and checked against its SHA256SUMS");
    string known = Path.Combine(Directory.CreateTempSubdirectory("omega-latest-").FullName, "latest.txt");
    try
    {
        var now = new DateTimeOffset(2026, 12, 31, 12, 0, 0, TimeSpan.Zero);
        File.WriteAllText(known, "v1.1.2 " + now.ToString("O"));
        using var nobody = new System.Net.Http.HttpClient { Timeout = TimeSpan.FromMilliseconds(1) };
        Check(VirageRun.LatestAsync(nobody, known, now.AddHours(1)).Result == "v1.1.2", "a recent answer is not asked again");
        Check(VirageRun.LatestAsync(nobody, known, now.AddDays(1)).Result == "v1.1.2", "a failed look keeps the last answer");
        var checks = new Dictionary<string, ModReleaseCheck> { ["kerosene"] = new("v1", "e", Checked: now) };
        ModReleaseCheck.Save(known, checks);
        var loaded = ModReleaseCheck.Load(known)["kerosene"];
        Check(loaded == checks["kerosene"] && loaded.IsFresh(now.AddHours(5)) && !loaded.IsFresh(now.AddHours(7)),
            "mod release answers are kept for a few hours, across launcher starts");
    }
    finally { Directory.Delete(Path.GetDirectoryName(known)!, recursive: true); }
    Check(VirageRun.Supported("1.1.2") && VirageRun.Supported("1.4.0") && !VirageRun.Supported("1.1.1") &&
        !VirageRun.Supported("2.0.0") && !VirageRun.Supported(null), "VIrage 1.x from 1.1.2 runs");

    string scenesRoot = Directory.CreateTempSubdirectory("omega-scenes-").FullName;
    try
    {
        string mods = Path.Combine(scenesRoot, "mods"), local = Path.Combine(scenesRoot, "local"), shipped = Path.Combine(scenesRoot, "shipped");
        Directory.CreateDirectory(Path.Combine(mods, "tracks", "zones"));
        File.WriteAllText(Path.Combine(mods, "tracks", "zones", "new-harbour.toml"), "");
        File.WriteAllText(Path.Combine(mods, "tracks", "zones", "fast-drive.toml"), "");
        VirageRun.UnpackScenes(shipped);
        var listed = VirageRun.Scenes(mods, local, shipped);
        Check(listed[0].Id == "portwatch" && listed.Single(scene => scene.Id == "zone-new-harbour").Name == "New harbour" &&
            listed.All(scene => scene.Id != "zone-fast-drive"), "a newer VIrage's zones appear once");
        Check(listed.Any(scene => scene.Name == "starfish-balcony (Custom)") && listed.Any(scene => scene.Name == "starfish-river (Custom)"),
            "the repository's scenes ship with the launcher");
        string mine = Directory.CreateDirectory(Path.Combine(local, "spots", "starfish-river")).FullName;
        foreach (string file in Directory.EnumerateFiles(Path.Combine(shipped, "spots", "starfish-river")))
            File.Copy(file, Path.Combine(mine, Path.GetFileName(file)));
        listed = VirageRun.Scenes(mods, local, shipped);
        Check(listed.Single(scene => scene.Id == "spot-starfish-river").Spot!.Folder == mine, "a local spot wins over a shipped one");
        var seriesX = VirageRun.Boards[0];
        Check(VirageRun.ChooseScene(listed, "portwatch", seriesX, "short") is { PortWatch: true, Route: VirageRun.ShortTrack } &&
            VirageRun.ChooseScene(listed, "portwatch", seriesX, "full") is { PortWatch: true, Short: false } &&
            !VirageRun.ChooseScene(listed, "city", seriesX, "short").PortWatch, "only PortWatch's own run counts for PortWatch");
        foreach (var (id, board) in new[] { ("portwatch", (VirageRun.Board?)null), ("../x", seriesX), ("spot-none", seriesX) })
        {
            bool refused = false;
            try { VirageRun.ChooseScene(listed, id, board, "short"); }
            catch (ArgumentException) { refused = true; }
            Check(refused, "an unlisted scene is refused: " + id);
        }
    }
    finally { Directory.Delete(scenesRoot, recursive: true); }

    Check(VirageRun.Resolution("""{"settings":{"start":{"applied":{"output":[3840,2160],"render":[2560,1440]}}},"port_settings":{"settings":{"upscaler":"dlss","upscaler_mode":"quality"}}}""") == "4K, from 1440p, DLSS Quality" &&
        VirageRun.Resolution("""{"settings":{"start":{"applied":{"output":[1920,1080],"render":[1920,1080]}}}}""") == "1080p" &&
        VirageRun.Resolution("""{"settings":{"start":{"applied":{"output":[3840,2160],"render":[2560,1440]}}},"port_settings":{"settings":{"upscaler":"default","upscaler_mode":"quality"}}}""") == "4K, from 1440p, Quality",
        "a run's resolution is read from its own document");
    Check(new[] { "x", "{}", "[]", """{"settings":{"start":{"applied":{"output":[1,"a"]}}}}""", """{"settings":5}""" }
        .All(json => VirageRun.Resolution(json) is null), "a document without a size gives no resolution");
    var old = new VirageRun.Result("a", default, 1, true, true, "Series X", "", "1.0.0", "", "", []);
    Check(VirageRun.PresetOf(old) is null && VirageRun.PresetOf(old with { PortWatch = true }) == "PortWatch Series X" &&
        VirageRun.PresetOf(old with { Preset = "Current settings" }) == "Current settings", "an older run's preset is not guessed");

    string series = Directory.CreateTempSubdirectory("omega-virage-").FullName;
    try
    {
        string first = Directory.CreateDirectory(Path.Combine(series, "pass_01_a")).FullName;
        string second = Directory.CreateDirectory(Path.Combine(series, "pass_02_vice-city-downtown-1")).FullName;
        foreach (string name in new[] { "run_01.json", "run_01.csv", "series_summary.json" })
            File.WriteAllText(Path.Combine(first, name), "{}");
        File.WriteAllText(Path.Combine(second, "prewarm.json"), "{}");
        Check(VirageRun.DowntownPass(series) is null, "a short run is not finished before the downtown pass is");
        foreach (string name in new[] { "run_01.json", "run_01.csv", "series_summary.json" })
            File.WriteAllText(Path.Combine(second, name), "{}");
        Directory.CreateDirectory(Path.Combine(series, "pass_03_cut"));
        File.WriteAllText(Path.Combine(series, "pass_03_cut", "prewarm.json"), "{}");
        Check(VirageRun.DowntownPass(series) == second, "the second pass is the downtown one");
        string zip = Path.Combine(series, "portwatch-results.zip");
        VirageRun.ZipPasses(series, zip);
        string shortSeries = Directory.CreateDirectory(Path.Combine(series, "short", "pass_01_vice-city-downtown-1-day-night")).FullName;
        foreach (string name in new[] { "run_01.json", "run_01.csv", "series_summary.json" })
            File.WriteAllText(Path.Combine(shortSeries, name), "{}");
        Check(VirageRun.DowntownPass(Path.Combine(series, "short")) == shortSeries, "a short run's downtown pass is its first");
        string flat = Directory.CreateDirectory(Path.Combine(series, "flat")).FullName;
        foreach (string name in new[] { "run_01.json", "run_01.csv", "series_summary.json" })
            File.WriteAllText(Path.Combine(flat, name), "{\"route\":\"vice-city-downtown-1-day-night\"}");
        Check(VirageRun.DowntownPass(flat) == flat, "a one-pass short run has no pass folders and is still finished");
        using var archive = System.IO.Compression.ZipFile.OpenRead(zip);
        var names = archive.Entries.Select(entry => entry.FullName).ToHashSet();
        Check(names.Contains("pass_01_a/run_01.csv") && names.Contains("pass_02_vice-city-downtown-1/run_01.json") &&
            !names.Any(name => name.StartsWith("pass_03", StringComparison.Ordinal)),
            "the ZIP holds each finished pass in its own folder");
    }
    finally
    {
        Directory.Delete(series, recursive: true);
    }

    var pass = VirageRun.ReadPass("""{"route":{"name":"city_60s"},"runs_valid":3,"runs_planned":3,"metrics":{"avg_fps":{"mean":41.5},"low_1pct_avg_fps":{"mean":30.25},"p99_ms":{"mean":33.1}}}""");
    Check(pass == new VirageRun.Pass("city_60s", 41.5, 30.25, 33.1, 3, 3), "a VIrage summary is read");
    Check(VirageRun.ReadPass("{}") is null && VirageRun.ReadPass("[]") is null && VirageRun.ReadPass("x") is null &&
        VirageRun.ReadPass("""{"metrics":{"avg_fps":null}}""") is null, "a summary without averages is no result");
    Check(VirageRun.Disturbed("""{"comparability":{"system_cleanliness":"ELEVATED_BACKGROUND_LOAD"}}""") &&
        !VirageRun.Disturbed("""{"comparability":{"system_cleanliness":"CLEAN"}}"""), "background load is reported");
    Check(VirageRun.NamesTrack("""{"notes":["pass 1/2 of track a (track_sha256 ab12)"]}""", "ab12") &&
        !VirageRun.NamesTrack("""{"notes":["pass 1/2 of track a (track_sha256 ab12)"]}""", "cd34"), "a result names its track");
    Check(VirageRun.Failure(true, 0) is null && VirageRun.Failure(false, 0) is not null &&
        VirageRun.Failure(true, 21) is not null && VirageRun.Failure(true, 22) is not null &&
        VirageRun.Failure(true, -1073741819)!.Contains("0xC0000005"), "each way a benchmark can fail has its reason");
    var manifest = System.Text.Json.Nodes.JsonNode.Parse(VirageRun.Manifest("V1",
        new Dictionary<string, string> { ["upscaler"] = "dlss", ["output"] = "" }))!;
    Check(manifest["port"]!.GetValue<string>() == "omega" && manifest["settings"]!.AsObject().Count == 1, "the port file lists the chosen settings");
    Check(new VirageRun.Result("a", default, 1, true, true, "", "", "", "", "", []).Mean(p => p.Fps) == 0, "a run without passes has no average");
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

// Mod folders: old installs are moved into mod-data in place, nothing is lost, and until a move
// worked the old folder is still the one in use.
{
    string root = Path.Combine(Path.GetTempPath(), "omega-modfolders-" + Guid.NewGuid().ToString("N"));
    void Put(string relative, string text)
    {
        string full = Path.Combine(root, relative);
        Directory.CreateDirectory(Path.GetDirectoryName(full)!);
        File.WriteAllText(full, text);
    }
    try
    {
        Put("kerosene/0.12.0-alpha/Kerosene.zip", "k");
        Put("kerosene-multi/1.1.1/Multi.zip", "m");
        Put("custom-mods/Mine.asi", "c");
        Put("darner/mods-off/Kerosene/settings.ini", "off");
        Put("mods-backup/2026-12-13_164723/Kerosene.asi", "b");
        Put("mods/Kerosene.asi", "live");
        Put("data/save.dat", "save");
        Check(ModFolders.Resolve(root, "kerosene") == Path.Combine(root, "kerosene"), "old kerosene folder used before the move");
        Check(ModFolders.Resolve(root, "off") == Path.Combine(root, "darner", "mods-off"), "old mods-off under darner used before the move");
        Check(ModFolders.Resolve(root, "custom") == Path.Combine(root, "custom-mods"), "old custom-mods used before the move");
        Check(ModFolders.Resolve(root, "backup") == Path.Combine(root, "mods-backup"), "old mods-backup used before the move");
        Check(ModFolders.Resolve(root, "kerosene-multi") == Path.Combine(root, "kerosene-multi"), "old kerosene-multi used before the move");
        Check(ModFolders.Resolve(root, "first-person") == Path.Combine(root, "mod-data", "first-person"), "missing folder resolves to the new place");

        // A file in use: that folder stays, the others move, the old one is still resolved.
        using (var held = new FileStream(Path.Combine(root, "kerosene-multi/1.1.1/Multi.zip"), FileMode.Open, FileAccess.Read, FileShare.None))
        {
            var first = ModFolders.Migrate(root);
            Check(first.Count == 4, "four folders moved while one was in use (" + first.Count + ")");
            Check(Directory.Exists(Path.Combine(root, "kerosene-multi")) && !Directory.Exists(Path.Combine(root, "mod-data", "kerosene-multi")), "folder in use stays");
            Check(ModFolders.Resolve(root, "kerosene-multi") == Path.Combine(root, "kerosene-multi"), "folder in use still resolves to the old place");
        }
        var second = ModFolders.Migrate(root);
        Check(second.Count == 1 && Directory.Exists(Path.Combine(root, "mod-data", "kerosene-multi", "1.1.1")), "folder moves at the next start");
        Check(ModFolders.Migrate(root).Count == 0, "migrating twice does nothing");
        Check(File.ReadAllText(Path.Combine(root, "mod-data", "kerosene", "0.12.0-alpha", "Kerosene.zip")) == "k", "kerosene store kept");
        Check(File.ReadAllText(Path.Combine(root, "mod-data", "custom", "Mine.asi")) == "c", "custom mods kept");
        Check(File.ReadAllText(Path.Combine(root, "mod-data", "off", "Kerosene", "settings.ini")) == "off", "Kerosene settings kept");
        Check(File.Exists(Path.Combine(root, "mod-data", "backup", "2026-12-13_164723", "Kerosene.asi")), "backups kept");
        Check(File.ReadAllText(Path.Combine(root, "mods", "Kerosene.asi")) == "live" && File.ReadAllText(Path.Combine(root, "data", "save.dat")) == "save", "live mods and saves untouched");
        Check(ModFolders.Resolve(root, "custom") == Path.Combine(root, "mod-data", "custom"), "new place used after the move");

        // A new place that already exists wins; the old one is left alone.
        Put("custom-mods/Other.asi", "o");
        Check(ModFolders.Migrate(root).Count == 0 && File.Exists(Path.Combine(root, "custom-mods", "Other.asi")), "existing new folder is not merged over");

        // The same move done by the PowerShell helper the mod install scripts use.
        string root2 = root + "-ps";
        Directory.CreateDirectory(Path.Combine(root2, "darner", "mods-off", "Kerosene"));
        File.WriteAllText(Path.Combine(root2, "darner", "mods-off", "Kerosene", "settings.ini"), "off");
        Directory.CreateDirectory(Path.Combine(root2, "kerosene", "0.13.0-alpha"));
        string script = Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "../../../../../scripts/Move-OmegaMods.ps1"));
        if (File.Exists(script))
        {
            var info = new System.Diagnostics.ProcessStartInfo("powershell.exe",
                ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command",
                 $". '{script}'; $before = Get-OmegaModFolder 'off' '{root2}'; Move-OmegaModFolders '{root2}'; $before; Get-OmegaModFolder 'off' '{root2}'"])
            { RedirectStandardOutput = true, UseShellExecute = false, CreateNoWindow = true };
            using var run = System.Diagnostics.Process.Start(info)!;
            string[] lines = run.StandardOutput.ReadToEnd().Split('\n', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            run.WaitForExit(60000);
            bool gameRunning = System.Diagnostics.Process.GetProcessesByName("omega").Length > 0;
            Check(lines.Length == 2 && lines[0] == Path.Combine(root2, "darner", "mods-off"), "script resolves the old mods-off first");
            Check(gameRunning || (lines.Length == 2 && lines[1] == Path.Combine(root2, "mod-data", "off") &&
                File.ReadAllText(Path.Combine(root2, "mod-data", "off", "Kerosene", "settings.ini")) == "off" &&
                Directory.Exists(Path.Combine(root2, "mod-data", "kerosene", "0.13.0-alpha"))), "script moves the folders and keeps the files");
        }
        if (Directory.Exists(root2)) Directory.Delete(root2, true);
    }
    finally { if (Directory.Exists(root)) Directory.Delete(root, true); }
}

// Names from before the runner stopped carrying its upstream's name still work (LegacyNames).
{
    var lines = new List<string> { "# header", "DARNER_VODKA_MNK=0", "DARNER_PANEL=1", "DARNER_ENV_VODKA_SCOPED_BARRIERS=0" };
    Check(LegacyNames.RenameSettingLines(lines, "DARNER_"), "old setting keys are found");
    Check(string.Join("|", lines) == "# header|DARNER_MOUSE_KEYBOARD=0|DARNER_PANEL=1|DARNER_ENV_OMEGA_SCOPED_BARRIERS=0", "old keys renamed in place, values kept");
    var both = new List<string> { "DARNER_VODKA_MNK=0", "DARNER_MOUSE_KEYBOARD=1" };
    LegacyNames.RenameSettingLines(both, "DARNER_");
    Check(string.Join("|", both) == "DARNER_MOUSE_KEYBOARD=1", "a key saved under the new name wins; the old line goes");
    var plain = new List<string> { "DARNER_PANEL=1", "# DARNER_VODKA_MNK=0" };
    Check(!LegacyNames.RenameSettingLines(plain, "DARNER_") && plain.Count == 2, "comments and unrelated lines are left alone");
    Check(LegacyNames.CurrentKey("OMEGA_VODKA_MNK") == "OMEGA_MOUSE_KEYBOARD" && LegacyNames.CurrentKey("OMEGA_PANEL") == "OMEGA_PANEL", "current key names");

    string cacheChoice = Path.Combine(Path.GetTempPath(), "omega-legacy-names-" + Guid.NewGuid().ToString("N"));
    string old = Path.Combine(cacheChoice, LegacyNames.OldCacheFolderName);
    Directory.CreateDirectory(old);
    File.WriteAllText(Path.Combine(old, "shader.bin"), "hours of work");
    try
    {
        string moved = LegacyNames.CacheDirectory(cacheChoice);
        Check(moved == Path.Combine(cacheChoice, LegacyNames.CacheFolderName) &&
            File.ReadAllText(Path.Combine(moved, "shader.bin")) == "hours of work" && !Directory.Exists(old), "a cache under the old folder name is renamed with its contents");
        Check(LegacyNames.CacheDirectory(cacheChoice) == moved, "the renamed cache is found again");
        Check(LegacyNames.CacheDirectory(Path.Combine(cacheChoice, "empty")) == Path.Combine(cacheChoice, "empty", LegacyNames.CacheFolderName), "a new cache folder takes the current name");
    }
    finally { if (Directory.Exists(cacheChoice)) Directory.Delete(cacheChoice, true); }
}

// Setup & Updates → Change folder: the runner moves, and the usual path keeps leading to it.
{
    string root = Path.Combine(Path.GetTempPath(), "omega-runner-folder-" + Guid.NewGuid().ToString("N"));
    string storage = Path.Combine(root, "Omega"), link = Path.Combine(storage, RunnerFolder.Name);
    string slot = Path.Combine("v063-0123456789abcdef-01234567", "streamline", "sl.dll");
    var folder = new RunnerFolder(link, storage);
    string? Move(string to, Func<bool>? running = null) => folder.Move(to, running ?? (() => false), _ => { });
    bool Works() => File.Exists(Path.Combine(link, "current.txt")) && File.ReadAllText(Path.Combine(link, slot)) == "runtime";
    bool Throws(Action action)
    {
        try { action(); return false; }
        catch (Exception e) when (e is IOException or InvalidOperationException) { return true; }
    }
    try
    {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.Combine(link, slot))!);
        File.WriteAllText(Path.Combine(link, "current.txt"), "v063-0123456789abcdef-01234567");
        File.WriteAllText(Path.Combine(link, slot), "runtime");
        File.SetAttributes(Path.Combine(link, slot), FileAttributes.ReadOnly);

        string games = Path.Combine(root, "Games & 100% more");
        Directory.CreateDirectory(games);
        Check(folder.Destination(games) == games, "an empty folder is used as it is");
        File.WriteAllText(Path.Combine(games, "mine.txt"), "keep");
        string target = Path.Combine(games, RunnerFolder.Name);
        Check(folder.Destination(games) == target, "a folder with files gets a runner folder inside it");
        Check(folder.Destination(Path.GetPathRoot(root)!) == Path.Combine(Path.GetPathRoot(root)!, RunnerFolder.Name), "a drive gets a runner folder");
        Check(folder.Destination("") is null && folder.Destination(link) is null, "the default folder is where the runner already is");
        Check(Throws(() => folder.Destination(Path.Combine(link, "inner"))) && Throws(() => folder.Destination(Path.Combine(storage, "other"))) &&
            Throws(() => folder.Destination(@"\\server\share")), "Omega's own folders and network folders are refused");

        Check(Throws(() => Move(target, () => true)) && Works() && folder.Custom is null, "nothing moves while the game runs");
        int asked = 0;
        Check(Throws(() => Move(target, () => asked++ > 0)) && Works() && !Directory.Exists(target), "a game started during the copy cancels the move");

        Check(Move(target) is null && folder.Custom == target && folder.Current == target && Works(), "the runner moves to the chosen folder");
        Check(Directory.GetDirectories(storage).Length == 1, "no old or temporary runner folder is left");
        File.WriteAllText(Path.Combine(link, "update.txt"), "new");
        Check(File.Exists(Path.Combine(target, "update.txt")), "an update through the usual path lands in the chosen folder");
        Check(folder.Destination(games) is null, "choosing the same folder again changes nothing");

        string second = Path.Combine(root, "second");
        Check(Move(second) is null && folder.Custom == second && Works() && !Directory.Exists(target), "a chosen folder can be changed again");
        Check(File.ReadAllText(Path.Combine(games, "mine.txt")) == "keep", "other files in the old place are kept");
        using (File.Open(Path.Combine(second, "current.txt"), FileMode.Open, FileAccess.Read, FileShare.Read))
            Check(Move(folder.Destination("")!) == second && folder.Custom is null && Works(), "going back to the default reports old files still in use");
        File.Delete(Path.Combine(second, "current.txt"));

        string used = Path.Combine(root, "used");
        Directory.CreateDirectory(Path.Combine(used, "empty"));
        Check(Throws(() => Move(used)) && Directory.Exists(Path.Combine(used, "empty")) && Works(), "a folder that is no longer empty is left alone");

        Move(target);
        File.SetAttributes(Path.Combine(target, slot), FileAttributes.Normal);
        Directory.Delete(target, true);
        Check(folder.Missing && !Works(), "a deleted runner folder is noticed");
        folder.Ensure();
        Check(!folder.Missing && Directory.Exists(target), "setup can use a deleted folder again");
        Directory.Delete(target, true);
        Check(Move(folder.Destination("")!) is null && folder.Custom is null && Directory.Exists(link), "a missing folder can be left for the default");
        Check(Move(second) is null && folder.Custom == second, "a folder can be chosen before the runner is installed");
    }
    finally
    {
        if (folder.Custom is not null) Directory.Delete(link);
        if (Directory.Exists(root))
        {
            foreach (string file in Directory.EnumerateFiles(root, "*", SearchOption.AllDirectories)) File.SetAttributes(file, FileAttributes.Normal);
            Directory.Delete(root, true);
        }
    }
}

{
    string root = Path.Combine(Path.GetTempPath(), "omega-local-build-" + Guid.NewGuid().ToString("N"));
    string slot = Path.Combine(root, "v063-0123456789abcdef-01234567");
    try
    {
        Directory.CreateDirectory(slot);
        Check(!RunnerFolder.LocalBuildSelected(root), "no selected runner is not a local build");
        File.WriteAllText(Path.Combine(root, "current.txt"), Path.GetFileName(slot));
        File.WriteAllText(Path.Combine(slot, "omega.exe"), "");
        Check(!RunnerFolder.LocalBuildSelected(root), "a released runner is replaced by an update");
        File.WriteAllText(Path.Combine(slot, "build-info.json"), "{ \"localSource\": false }");
        Check(!RunnerFolder.LocalBuildSelected(root), "a runner built from the patches is replaced by an update");
        // Windows PowerShell writes the file with a byte order mark.
        File.WriteAllText(Path.Combine(slot, "build-info.json"), "{ \"localSource\": true }", new System.Text.UTF8Encoding(true));
        Check(RunnerFolder.LocalBuildSelected(root), "a runner built from local source is kept by a launcher update");
        File.Delete(Path.Combine(slot, "omega.exe"));
        Check(!RunnerFolder.LocalBuildSelected(root), "a local build that is gone is replaced");
    }
    finally { Directory.Delete(root, true); }
}

// Updates remove older runners under both kinds of folder name.
{
    string root = Path.Combine(Path.GetTempPath(), "omega-runner-names-" + Guid.NewGuid().ToString("N"));
    string[] names = ["v063-0123456789abcdef-01234567", "Omega-RunnerNG-V3.1.0", "Omega-RunnerNG-V1234+abc1234", "Omega-RunnerNG-V1234+abc1234-2"];
    try
    {
        foreach (string name in names)
        {
            Directory.CreateDirectory(Path.Combine(root, name));
            File.WriteAllText(Path.Combine(root, name, "omega.exe"), "");
        }
        File.WriteAllText(Path.Combine(root, "current.txt"), names[^1]);
        File.SetLastWriteTimeUtc(Path.Combine(root, "current.txt"), DateTime.UtcNow.AddSeconds(2));
        RunnerSlots.Tidy(root, true, () => false);
        Check(Directory.GetDirectories(root).Select(Path.GetFileName).SequenceEqual([names[^1]]), "old and new runner folder names are both tidied");
    }
    finally { Directory.Delete(root, true); }
}

// Updates leave only the selected runner; Nightly also keeps the last Stable one.
{
    string root = Path.Combine(Path.GetTempPath(), "omega-runner-slots-" + Guid.NewGuid().ToString("N"));
    string Name(char digit) => $"v063-{new string(digit, 16)}-01234567";
    bool Has(char digit) => Directory.Exists(Path.Combine(root, Name(digit)));
    void Add(char digit)
    {
        string slot = Path.Combine(root, Name(digit));
        Directory.CreateDirectory(slot);
        File.WriteAllText(Path.Combine(slot, "omega.exe"), "");
    }
    void Select(char digit)
    {
        File.WriteAllText(Path.Combine(root, "current.txt"), Name(digit));
        File.SetLastWriteTimeUtc(Path.Combine(root, "current.txt"), DateTime.UtcNow.AddSeconds(2));
    }
    try
    {
        Add('a'); Add('b'); Select('b');
        RunnerSlots.Tidy(root, true, () => true);
        Check(Has('a') && Has('b'), "no runner is deleted while the game runs");
        RunnerSlots.Tidy(root, true, () => false);
        Check(!Has('a') && Has('b'), "Stable keeps only the selected runner");
        Add('c'); Select('c'); Add('d'); Select('d');
        RunnerSlots.Tidy(root, false, () => false);
        Check(Has('b') && !Has('c') && Has('d'), "Nightly keeps the selected runner and the last Stable one");
        using (File.Open(Path.Combine(root, Name('b'), "omega.exe"), FileMode.Open, FileAccess.Read, FileShare.None))
        {
            RunnerSlots.Tidy(root, true, () => false);
            Check(Has('b') && Has('d'), "a runner with a file in use is left whole");
        }
        Add('e');
        Directory.SetCreationTimeUtc(Path.Combine(root, Name('e')), DateTime.UtcNow.AddMinutes(5));
        RunnerSlots.Tidy(root, true, () => false);
        Check(!Has('b') && Has('d') && Has('e'), "a build that is not selected yet is kept");
        Add('f');
        File.WriteAllText(Path.Combine(root, "current.txt"), "..");
        RunnerSlots.Tidy(root, true, () => false);
        Check(Has('d') && Has('f'), "nothing is deleted without a working selected runner");
    }
    finally { if (Directory.Exists(root)) Directory.Delete(root, true); }
}

Check(GameArguments.Split(["-one", "-width 1920", "-name \"two words\""]).SequenceEqual(["-one", "-width", "1920", "-name", "two words"]),
    "launch argument rows split at spaces and keep quoted spaces");
Check(GameArguments.Clean(["  -a ", "", "  "])!.SequenceEqual(["-a"]) && GameArguments.Clean([" "]) is null &&
      GameArguments.Split(null).Count == 0, "empty launch argument rows are dropped");

{
    string release = new('a', 40), other = new('b', 40);
    Check(UpdateVersions.RollBackNeeded("v2.1.0", "2.1.0", release, other, true) &&
          UpdateVersions.RollBackNeeded("v2.1.0", "2.1.0", release, other, false) &&
          UpdateVersions.RollBackNeeded("v2.2.0", "2.1.0", release, other, true),
        "a build that is not the Stable release still has to be rolled back");
    Check(!UpdateVersions.RollBackNeeded("v2.1.0", "2.1.0", release, release, true) &&
          !UpdateVersions.RollBackNeeded("v2.2.0", "2.1.0", release, other, false),
        "the installed release needs no roll back, and a newer release is an ordinary update");
    Check(UpdateVersions.RollBackNeeded("v2.1.0", "2.1.0", null, other, true) &&
          !UpdateVersions.RollBackNeeded("v2.1.0", "2.1.0", "Main", other, false),
        "an unknown release commit leaves the roll back as it was");
    Check(!UpdateVersions.GoesBack("v3.1.0", "3.0.1") && UpdateVersions.GoesBack("v3.1.0", "3.1.0") &&
          UpdateVersions.GoesBack("v3.0.1", "3.1.0"),
        "only a higher release number is offered as an update rather than a roll back");
    Check(StandaloneRelease.NightlyLabel(other, 1035) == "Nightly v1035 (bbbbbbb)" &&
          StandaloneRelease.NightlyLabel(other, null) == "Nightly bbbbbbb",
        "a Nightly is named by its number and commit");
}

Console.WriteLine($"{count - failures}/{count} checks passed.");
return failures == 0 ? 0 : 1;
