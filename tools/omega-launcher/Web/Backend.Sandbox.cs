using System.Diagnostics;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string PrepareSandbox(ProcessStartInfo start, string game, string storyData)
    {
        string title = SaveTitleDirectory(game);
        var (checkpoint, source) = FindKeroseneSeed(title, storyData);
        if (checkpoint is null)
            throw new IOException("Sandbox needs a Building a Life checkpoint or the checkpoint selected for Kerosene MP.");

        string parent = Path.Combine(PlayerProfiles.Root, "sandbox");
        Directory.CreateDirectory(parent);
        string session = Path.Combine(parent, Guid.NewGuid().ToString("N"));
        string data = Path.Combine(session, "data");
        string mods = Path.Combine(session, "mods");
        string saves = Path.Combine(data, title, "saves");
        Directory.CreateDirectory(mods);
        try
        {
            CopyVodkaDirectory(checkpoint, Path.Combine(saves, Path.GetRelativePath(source, checkpoint)));
            CopyKeroseneProfileSettings(title, storyData, saves);
            SeedKeroseneAutosaveAt(saves);
            foreach (string plugin in new[] { "ViceHook.dll", "Kerosene.asi" })
            {
                string file = Path.Combine(KeroseneMods, plugin);
                File.Copy(File.Exists(file) ? file : file + OffSuffix, Path.Combine(mods, plugin));
            }
            string resources = Path.Combine(KeroseneMods, "Kerosene");
            if (Directory.Exists(resources)) CopyVodkaDirectory(resources, Path.Combine(mods, "Kerosene"));
            start.Environment["LARP_DATA_DIR"] = data;
            start.Environment["LARP_MODS_DIR"] = mods;
            start.Environment["LARP_NO_MODS"] = "0";
            start.Environment.Remove("OMEGA_CUSTOM_MODS_DIR");
            start.Environment["OMEGA_PREVIEW_TRAINER"] = "0";
            start.Environment["OMEGA_COOP_PADS"] = "0";
            start.Environment["OMEGA_PLAYTIME"] = "0";
            start.Environment["VICTORY_ACH_DIR"] = Path.Combine(session, "achievements");
            return session;
        }
        catch
        {
            Directory.Delete(session, recursive: true);
            throw;
        }
    }
}
