using System.Security.Cryptography;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    // The game keeps its own in-game settings (graphics, audio, video, HDR) in
    // <data>\<title>\storage\settings\settings.xml, one copy per data folder. Single player,
    // VI-MP and ReVIvedMP each use their own folder, so settings changed in single player never
    // reached the multiplayer modes. Copy single player's file into the multiplayer folder
    // whenever single player's copy has changed since the last copy (a hash marker beside the
    // target), so changes made inside multiplayer stay until single player's settings change.
    // Keybinds are not touched here: they come from bindings.ini via LARP_MNK_BINDINGS.
    // Off switch: OMEGA_SYNC_GAME_SETTINGS=0 in the runner settings file.
    private void SyncGameSettingsTo(string targetData, string game)
    {
        try
        {
            if (fileValues.GetValueOrDefault("OMEGA_SYNC_GAME_SETTINGS") == "0") return;
            string title = SaveTitleDirectory(game);
            string source = Path.Combine(PlayerProfiles.Data, title, "storage", "settings", "settings.xml");
            if (!File.Exists(source)) return;
            byte[] bytes;
            using (var stream = new FileStream(source, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete))
            using (var copy = new MemoryStream())
            {
                stream.CopyTo(copy);
                bytes = copy.ToArray();
            }
            if (bytes.Length == 0) return;
            string hash = Convert.ToHexString(SHA256.HashData(bytes));
            string folder = Path.Combine(targetData, title, "storage", "settings");
            string target = Path.Combine(folder, "settings.xml");
            string marker = Path.Combine(folder, "settings.xml.omega-sync");
            if (File.Exists(target) && File.Exists(marker) && File.ReadAllText(marker).Trim() == hash) return;
            Directory.CreateDirectory(folder);
            string temporary = target + ".omega-tmp";
            File.WriteAllBytes(temporary, bytes);
            File.Move(temporary, target, overwrite: true);
            File.WriteAllText(marker, hash);
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or InvalidDataException)
        {
            // Settings carry-over is best effort; never block opening the multiplayer mode.
        }
    }
}
