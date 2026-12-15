using System.Diagnostics;

namespace OmegaLauncher.Web;

// Single Player's Sandbox: the start menu's Single Player page (runner patch vodka-82) offers
// Story and Sandbox. Story plays the usual saves in data\. Sandbox keeps its own saves in
// sandbox-single\<title>\saves, started once from the chapter one save Kerosene MP used
// (kerosene-mp-chapter1). Only the saves move (OMEGA_COOP_SAVE_DIR): the title storage,
// settings and mods stay the story's.
internal sealed partial class Backend
{
    private static string SoloSandboxRoot => Path.Combine(PlayerProfiles.Root, "sandbox-single");

    private static string SoloSandboxSaves(string title) => Path.Combine(SoloSandboxRoot, title, "saves");

    /// The Sandbox saves exist, or the chapter one save that starts them does.
    private static bool SoloSandboxReady(string game)
    {
        try
        {
            string title = SaveTitleDirectory(game);
            return Directory.Exists(SoloSandboxSaves(title)) ||
                FindKeroseneSeed(title, PlayerProfiles.Data).Slot is not null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.Xml.XmlException or InvalidDataException)
        {
            Trace.TraceWarning("Could not check the Sandbox saves: {0}", e.Message);
            return false;
        }
    }

    /// Points the run at the Sandbox saves, making them from the chapter one save the first time.
    private static void PrepareSoloSandbox(ProcessStartInfo start, string game, string storyData)
    {
        string title = SaveTitleDirectory(game);
        string saves = SoloSandboxSaves(title);
        if (!Directory.Exists(saves))
        {
            var (checkpoint, source) = FindKeroseneSeed(title, storyData);
            if (checkpoint is null)
                throw new IOException("Sandbox needs the chapter one save in " + ChapterOneTemplate(title) + ".");
            string parent = Path.GetDirectoryName(saves)!;
            Directory.CreateDirectory(parent);
            string pending = Path.Combine(parent, $".saves-{Guid.NewGuid():N}");
            try
            {
                CopyVodkaDirectory(checkpoint, Path.Combine(pending, Path.GetRelativePath(source, checkpoint)));
                CopyKeroseneProfileSettings(title, storyData, pending);
                SeedKeroseneAutosaveAt(pending);
                Directory.Move(pending, saves);
            }
            finally
            {
                RemoveTemporaryGameSession(pending);
            }
        }
        start.Environment["OMEGA_COOP_SAVE_DIR"] = saves;
        start.Environment["OMEGA_MODE_PLAYTIME_DIR"] = Path.GetDirectoryName(saves)!;
    }
}
