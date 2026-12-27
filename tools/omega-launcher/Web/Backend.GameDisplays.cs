using System.Runtime.InteropServices;
using System.Text.Json;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    // Match the runner's monitor device path. The GDI display number can change
    // after a dock reconnects. On systems without a path, both accept the GDI name.
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct DisplayDevice
    {
        public int Size;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Description;
        public uint Flags;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Id;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string Key;
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool EnumDisplayDevicesW(string device, uint index, ref DisplayDevice result, uint flags);

    private sealed record GameScreen(string Id, string Device, string Label, int Width, int Height, bool Primary);

    private static List<GameScreen> GameDisplays()
    {
        var result = new List<GameScreen>();
        try
        {
            foreach (var screen in Screen.AllScreens)
            {
                var device = screen.DeviceName;
                var mode = new DevMode { Size = (short)Marshal.SizeOf<DevMode>() };
                bool physical = EnumDisplaySettingsW(device, -1, ref mode) && mode.PelsWidth > 0 && mode.PelsHeight > 0;
                var (width, height) = physical ? (mode.PelsWidth, mode.PelsHeight) : (screen.Bounds.Width, screen.Bounds.Height);
                var id = device;
                const uint InterfaceName = 1, Active = 1;
                for (uint index = 0; index < 64; index++)
                {
                    var monitor = new DisplayDevice { Size = Marshal.SizeOf<DisplayDevice>() };
                    if (!EnumDisplayDevicesW(device, index, ref monitor, InterfaceName)) break;
                    if ((monitor.Flags & Active) == 0) continue;
                    if (monitor.Id is { Length: > 0 } path && RunnerEnvironment.IsDisplay(path)) id = path;
                    break;
                }
                if (!RunnerEnvironment.IsDisplay(id)) continue;
                var number = new string(device.Where(char.IsAsciiDigit).ToArray());
                string label = $"Display {number} ({width} x {height})" + (screen.Primary ? " - Primary" : "");
                result.Add(new(id, device, label, width, height, screen.Primary));
            }
        }
        catch (Exception e) when (e is DllNotFoundException or EntryPointNotFoundException or System.ComponentModel.Win32Exception)
        {
            // A missing monitor list must not stop launcher startup.
        }
        return result;
    }

    // Recommendations use the same output as the next story launch.
    private (int Width, int Height)? GameMonitor()
    {
        var displays = GameDisplays();
        string? chosen = fileValues.GetValueOrDefault("OMEGA_GAME_DISPLAY");
        if (string.IsNullOrEmpty(chosen) && fileValues.GetValueOrDefault("OMEGA_ENV_LARP_WINDOW_MEMORY") == "1"
            && GamePath() is { } game)
        {
            try
            {
                string path = Path.Combine(PlayerProfiles.Data, SaveTitleDirectory(game), "game-window.json");
                using var stream = File.OpenRead(path);
                if (stream.Length <= 16 * 1024)
                {
                    using var json = JsonDocument.Parse(stream);
                    var root = json.RootElement;
                    if (root.TryGetProperty("version", out var version) && version.GetInt32() == 1 &&
                        root.TryGetProperty("display", out var display)) chosen = display.GetString();
                }
            }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException or
                InvalidOperationException or FormatException or System.Xml.XmlException or InvalidDataException)
            {
                // A missing or unreadable placement uses the primary display.
            }
        }
        var selected = displays.FirstOrDefault(screen => screen.Id.Equals(chosen, StringComparison.OrdinalIgnoreCase)
            || screen.Device.Equals(chosen, StringComparison.OrdinalIgnoreCase)) ?? displays.FirstOrDefault(screen => screen.Primary);
        return selected is null ? null : (selected.Width, selected.Height);
    }
}
