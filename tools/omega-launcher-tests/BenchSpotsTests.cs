using OmegaLauncher;

internal static class BenchSpotsTests
{
    private static void Files(Action<bool, string> check)
    {
        string root = Directory.CreateTempSubdirectory("omega-spot-files-").FullName;
        try
        {
            string benchmarks = Path.Combine(root, "benchmarks"), checkout = Path.Combine(root, "checkout");
            string folder = Directory.CreateDirectory(Path.Combine(benchmarks, "spots", "one")).FullName;
            File.WriteAllText(Path.Combine(folder, "one.toml"), "# one (x)\n[[passes]]\nname = \"one\"\n");
            File.WriteAllText(Path.Combine(folder, "one.json"), "{ \"name\": \"one\", \"track\": \"one.toml\" }");
            File.WriteAllText(Path.Combine(folder, "spot.txt"),
                "name = one\ncamera = 1, 2, 3\nhour = 6\nweather = am_fog\n# x -Out one.toml\n");
            BenchSpotFiles.Rename(benchmarks, "one", "two");
            var spot = BenchSpots.List(benchmarks).Single();
            check(spot.Name == "two" && !Directory.Exists(folder) && spot.Text.Contains("-Out two.toml") &&
                File.ReadAllText(spot.Track).Contains("name = \"two\"") &&
                File.ReadAllText(Path.Combine(spot.Folder, "two.json")).Contains("\"two.toml\""), "A renamed spot is renamed everywhere");
            bool refused = false;
            try { BenchSpotFiles.Rename(benchmarks, "two", "../x"); }
            catch (IOException) { refused = true; }
            check(refused && !BenchSpotFiles.ValidId("com1"), "A rename cannot leave the spots folder");

            string target = Path.Combine(checkout, "bench", "custom", "two", "two.json");
            check(BenchSpotFiles.AddToRepo(benchmarks, "two", checkout, "someone", false) && File.Exists(target),
                "Add to repo copies the spot");
            File.WriteAllText(target, "{}");
            check(!BenchSpotFiles.AddToRepo(benchmarks, "two", checkout, "someone", false) && File.ReadAllText(target) == "{}",
                "A different spot in the checkout is not replaced unasked");
            File.AppendAllText(Path.Combine(spot.Folder, "spot.txt"), "# C:\\Users\\someone\n");
            refused = false;
            try { BenchSpotFiles.AddToRepo(benchmarks, "two", checkout, "someone", true); }
            catch (IOException) { refused = true; }
            check(refused, "A spot naming this PC does not go into the repository");
        }
        finally { Directory.Delete(root, recursive: true); }
    }

    internal static void Run(Action<bool, string> check)
    {
        Files(check);
        string root = Directory.CreateTempSubdirectory("omega-spots-").FullName;
        try
        {
            string mods = Directory.CreateDirectory(Path.Combine(root, "mods")).FullName;
            string active = Path.Combine(mods, BenchSpots.Plugin), off = active + ModModes.Off;
            string source = BenchSpots.Source(Path.Combine(root, "slot"));
            Directory.CreateDirectory(Path.GetDirectoryName(source)!);
            File.WriteAllText(source, "one");
            BenchSpots.Sync(mods, source, installed: false, load: true);
            check(!File.Exists(active) && !File.Exists(off), "Bench spots starts off");
            BenchSpots.Sync(mods, source, installed: true, load: false);
            check(!File.Exists(active) && File.ReadAllText(off) == "one", "The plugin stays off without Kerosene in Story");
            BenchSpots.Sync(mods, source, installed: true, load: true);
            check(!File.Exists(off) && File.ReadAllText(active) == "one", "Sandbox activates the plugin with Kerosene");
            File.WriteAllText(source, "two");
            BenchSpots.Sync(mods, source, installed: true, load: true);
            check(File.ReadAllText(active) == "two", "A runner change refreshes even a same-size plugin");
            BenchSpots.Sync(mods, source, installed: true, load: false);
            check(!File.Exists(active) && File.ReadAllText(off) == "two", "Returning to Story leaves no active plugin");
            BenchSpots.Sync(mods, null, installed: false, load: false);
            check(!File.Exists(active) && !File.Exists(off), "Removing Bench spots removes both forms");

            string benchmarks = Path.Combine(root, "benchmarks");
            const string name = "river-2";
            string folder = Directory.CreateDirectory(Path.Combine(benchmarks, "spots", name)).FullName;
            string text = "name = river-2\ncamera = -1.234567, 204.5, 7\nyaw = -45\npitch = 3\nhour = 6\n" +
                "weather = am_cloudy\nplayer = 8, 9, 10\n# command";
            File.WriteAllText(Path.Combine(folder, "spot.txt"), text);
            File.WriteAllText(Path.Combine(folder, name + ".toml"), "track");
            check(!BenchSpots.List(benchmarks).Any(), "A partial spot is ignored");
            File.WriteAllText(Path.Combine(folder, name + ".json"), "{}");
            var saved = BenchSpots.List(benchmarks).Single();
            check(saved.Name == name && saved.Camera == "-1.234567, 204.5, 7" && saved.Hour == 6 &&
                saved.Weather == "overcast" && saved.Text == text && File.ReadAllText(saved.Track) == "track",
                "My spots shows the rendered camera and copies the complete text");
            bool Refused(string id)
            {
                try { BenchSpots.Delete(benchmarks, id); return false; }
                catch (IOException) { return true; }
            }
            check(new[] { "", ".", "..", "../river-2", @"..\river-2", folder, name + "\n" }.All(Refused),
                "Delete accepts only a spot id");
            string extra = Path.Combine(folder, "notes.txt");
            File.WriteAllText(extra, "keep");
            check(Refused(name) && File.Exists(extra) && File.Exists(saved.Track), "Extra files protect a spot from deletion");
            File.Delete(extra);
            string other = Directory.CreateDirectory(Path.Combine(root, "other")).FullName;
            string link = Path.Combine(other, "spots");
            try { Directory.CreateSymbolicLink(link, Path.GetDirectoryName(folder)!); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or PlatformNotSupportedException)
            {
                // Creating a symbolic link can require an extra privilege on Windows.
            }
            if (Directory.Exists(link))
            {
                bool refused = false;
                try { BenchSpots.Delete(other, name); } catch (IOException) { refused = true; }
                check(refused && File.Exists(saved.Track), "A redirected spots root cannot be used for deletion");
                Directory.Delete(link);
            }
            BenchSpots.Delete(benchmarks, name);
            check(!Directory.Exists(folder) && Directory.Exists(benchmarks), "Delete removes only the selected spot");
        }
        finally { Directory.Delete(root, recursive: true); }
    }
}
