using System.IO.Compression;
using System.Text.Json;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static readonly string MenuArtSettingsPath = Path.Combine(OmegaPaths.Root, "launcher-ng", "menu-art.json");
    private static readonly string DebugModeSettingsPath = Path.Combine(OmegaPaths.Root, "launcher-ng", "debug-mode.json");
    private static readonly HashSet<string> MenuArtNames = new(
        ["continue.bmp", "vi-mp.bmp", "kerosene.bmp", "settings.bmp", "sandbox.bmp", "co-op.bmp", "fluxer.bmp",
         .. Enumerable.Range(1, 9).Select(i => $"continue-{i:00}.bmp")], StringComparer.OrdinalIgnoreCase);

    private static bool DebugModeEnabled => ReadBooleanSetting(DebugModeSettingsPath, false);
    private static bool MenuArtEnabled => DebugModeEnabled && ReadBooleanSetting(MenuArtSettingsPath, false);

    private static bool ReadBooleanSetting(string path, bool fallback)
    {
        try
        {
            if (!File.Exists(path)) return fallback;
            using var document = JsonDocument.Parse(File.ReadAllBytes(path));
            return document.RootElement.GetBoolean();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or InvalidOperationException) { return fallback; }
    }

    private object MenuArtState()
    {
        int count = 0;
        try
        {
            string folder = Path.Combine(OmegaPaths.Root, "menu-art");
            if (Directory.Exists(folder))
                count = Directory.EnumerateFiles(folder, "*.bmp", SearchOption.TopDirectoryOnly).Count(p => MenuArtNames.Contains(Path.GetFileName(p)));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return new { debugMode = DebugModeEnabled, enabled = MenuArtEnabled, count };
    }

    private object SetDebugMode(bool enabled)
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(DebugModeSettingsPath)!);
            File.WriteAllText(DebugModeSettingsPath, JsonSerializer.Serialize(enabled));
            PushState();
            return new { changed = true, message = enabled ? "Debug settings unlocked." : "Debug settings hidden. The start menu uses the built-in tiles." };
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return new { changed = false, message = "Could not save the debug-mode setting." };
        }
    }

    private object SetMenuArtEnabled(bool enabled)
    {
        if (enabled && !DebugModeEnabled)
            return new { changed = false, message = "Unlock Debug settings in About before enabling local menu art." };
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(MenuArtSettingsPath)!);
            File.WriteAllText(MenuArtSettingsPath, JsonSerializer.Serialize(enabled));
            PushState();
            return new { changed = true, message = enabled ? "Local menu art is on." : "Local menu art is off; built-in artwork will be used." };
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return new { changed = false, message = "Could not save the menu-art setting." };
        }
    }

    private object ImportMenuArtPack()
    {
        using var dialog = new OpenFileDialog { Title = "Import local menu-art ZIP", Filter = "ZIP image pack (*.zip)|*.zip", CheckFileExists = true };
        if (dialog.ShowDialog(window) != DialogResult.OK) return new { changed = false, message = "Import cancelled." };
        try
        {
            var accepted = new Dictionary<string, byte[]>(StringComparer.OrdinalIgnoreCase);
            using (var archive = ZipFile.OpenRead(dialog.FileName))
            {
                long total = 0;
                foreach (var entry in archive.Entries)
                {
                    if (entry.FullName.EndsWith('/') || entry.FullName.EndsWith('\\')) continue;
                    string[] parts = entry.FullName.Replace('\\', '/').Split('/');
                    if (parts.Length > 2 || (parts.Length == 2 && !parts[0].Equals("menu-art", StringComparison.OrdinalIgnoreCase))) continue;
                    string name = parts[^1];
                    if (!MenuArtNames.Contains(name)) continue;
                    if (entry.Length is <= 0 or > 12_000_000 || (total += entry.Length) > 80_000_000)
                        throw new InvalidDataException("The pack is too large.");
                    using var input = entry.Open();
                    using var output = new MemoryStream((int)entry.Length);
                    byte[] buffer = new byte[16 * 1024];
                    int read;
                    while ((read = input.Read(buffer, 0, buffer.Length)) > 0)
                    {
                        if (output.Length + read > 12_000_000)
                            throw new InvalidDataException("An image expands beyond the 12 MB limit.");
                        output.Write(buffer, 0, read);
                    }
                    byte[] bytes = output.ToArray();
                    ValidateMenuBitmap(bytes);
                    accepted[name] = bytes;
                }
            }
            if (accepted.Count == 0) throw new InvalidDataException("The ZIP contains no recognized menu-art BMP files.");
            string destination = Path.Combine(OmegaPaths.Root, "menu-art");
            Directory.CreateDirectory(destination);
            foreach (var (name, bytes) in accepted)
                File.WriteAllBytes(Path.Combine(destination, name), bytes);
            // Importing turns local artwork on. The user can turn it off again in this panel.
            Directory.CreateDirectory(Path.GetDirectoryName(MenuArtSettingsPath)!);
            File.WriteAllText(MenuArtSettingsPath, "true");
            Directory.CreateDirectory(Path.GetDirectoryName(DebugModeSettingsPath)!);
            File.WriteAllText(DebugModeSettingsPath, "true");
            PushState();
            return new { changed = true, message = $"Imported {accepted.Count} local image{(accepted.Count == 1 ? "" : "s")}. Matching files were replaced; other files were kept." };
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidDataException or InvalidOperationException or NotSupportedException)
        {
            return new { changed = false, message = "Could not import that pack: " + e.Message };
        }
    }

    private static void ValidateMenuBitmap(byte[] bytes)
    {
        if (bytes.Length < 54 || bytes[0] != (byte)'B' || bytes[1] != (byte)'M')
            throw new InvalidDataException("Every image must be a 24-bit BMP.");
        int width = BitConverter.ToInt32(bytes, 18), height = BitConverter.ToInt32(bytes, 22);
        ushort depth = BitConverter.ToUInt16(bytes, 28);
        uint compression = BitConverter.ToUInt32(bytes, 30), offset = BitConverter.ToUInt32(bytes, 10);
        if (width is < 1 or > 2048 || height is < 1 or > 2048 || depth != 24 || compression != 0 || offset >= bytes.Length)
            throw new InvalidDataException("Every image must be an uncompressed 24-bit BMP, at most 2048 pixels per side.");
        long stride = ((long)width * 3 + 3) & ~3L;
        if (offset + stride * Math.Abs((long)height) > bytes.Length)
            throw new InvalidDataException("A BMP file is incomplete.");
    }
}
