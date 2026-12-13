using System.Diagnostics;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string SandboxCheckpoint(string title) =>
        Path.Combine(PlayerProfiles.Root, "sandbox", "checkpoint", title, "saves");

    private static bool HasSandboxCheckpoint(string game)
    {
        string title = SaveTitleDirectory(game);
        return Directory.Exists(SandboxCheckpoint(title)) ||
            FindSandboxSeed(title, PlayerProfiles.Data).Slot is not null;
    }

    private static (string? Slot, string Root) FindSandboxSeed(string title, string storyData)
    {
        string story = Path.Combine(storyData, title, "saves");
        return FindBuildingALife(story) is { } checkpoint ? (checkpoint, story) : FindKeroseneSeed(title, storyData);
    }

    private static string EnsureSandboxCheckpoint(string title, string storyData)
    {
        string template = SandboxCheckpoint(title);
        if (Directory.Exists(template)) return template;

        var (checkpoint, source) = FindSandboxSeed(title, storyData);
        if (checkpoint is null)
            throw new IOException("Sandbox needs a Building a Life checkpoint or the checkpoint prepared for Kerosene MP.");

        string destination = Path.GetDirectoryName(template)!;
        string parent = Path.GetDirectoryName(destination)!;
        Directory.CreateDirectory(parent);
        string pending = Path.Combine(parent, $".checkpoint-{Guid.NewGuid():N}");
        try
        {
            string saves = Path.Combine(pending, "saves");
            CopyVodkaDirectory(checkpoint, Path.Combine(saves, Path.GetRelativePath(source, checkpoint)));
            CopyKeroseneProfileSettings(title, storyData, saves);
            SeedKeroseneAutosaveAt(saves);
            Directory.Move(pending, destination);
        }
        catch (IOException) when (Directory.Exists(template))
        {
            // Another launcher prepared the same baseline first.
        }
        finally
        {
            RemoveTemporaryGameSession(pending);
        }
        return template;
    }

    private static string PrepareSandbox(ProcessStartInfo start, string game, string storyData)
    {
        string title = SaveTitleDirectory(game);
        string template = EnsureSandboxCheckpoint(title, storyData);
        string session = Path.Combine(PlayerProfiles.Root, "sandbox", "sessions", Guid.NewGuid().ToString("N"));
        string data = Path.Combine(session, "data");
        string mods = Path.Combine(session, "mods");
        try
        {
            CopyVodkaDirectory(template, Path.Combine(data, title, "saves"));
            Directory.CreateDirectory(mods);
            foreach (string plugin in new[] { "ViceHook.dll", "Kerosene.asi" })
            {
                string file = Path.Combine(KeroseneMods, plugin);
                File.Copy(File.Exists(file) ? file : file + OffSuffix, Path.Combine(mods, plugin));
            }
            string resources = Path.Combine(KeroseneMods, "Kerosene");
            if (Directory.Exists(resources)) CopyVodkaDirectory(resources, Path.Combine(mods, "Kerosene"));
            string titleStorage = Path.Combine(storyData, title, "storage");
            if (Directory.Exists(titleStorage))
                CopyVodkaDirectory(titleStorage, Path.Combine(data, title, "storage"));

            start.Environment["LARP_DATA_DIR"] = data;
            start.Environment["LARP_MODS_DIR"] = mods;
            start.Environment["LARP_NO_MODS"] = "0";
            start.Environment["OMEGA_SANDBOX"] = "1";
            start.Environment.Remove("OMEGA_CUSTOM_MODS_DIR");
            start.Environment["OMEGA_PREVIEW_TRAINER"] = "0";
            start.Environment["OMEGA_PLAYTIME"] = "0";
            start.Environment["VICTORY_ACH_DIR"] = Path.Combine(session, "achievements");
            return session;
        }
        catch
        {
            RemoveTemporaryGameSession(session);
            throw;
        }
    }

    private static void RemoveTemporaryGameSession(string path)
    {
        try
        {
            if (Directory.Exists(path)) Directory.Delete(path, recursive: true);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            Trace.TraceWarning("Could not clean up temporary game session: {0}", e.Message);
        }
    }
}
