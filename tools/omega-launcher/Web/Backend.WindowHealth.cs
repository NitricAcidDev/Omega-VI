using System.Diagnostics;
using System.Runtime.InteropServices;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    [DllImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool IsHungAppWindow(nint window);

    // IsHungAppWindow is a snapshot. Sample off the UI thread, without sending
    // a message to a game that may be stuck waiting for a graphics operation.
    private Task WatchGameWindowAsync(int processId) => Task.Run(async () =>
    {
        try
        {
            using var game = Process.GetProcessById(processId);
            string log = Path.Combine(StateDir, "game-window.log");
            File.WriteAllText(log, $"{DateTimeOffset.UtcNow:O} Watching window for PID {processId}.{Environment.NewLine}");
            Task exit = game.WaitForExitAsync();
            DateTimeOffset? stalled = null;
            while (await Task.WhenAny(exit, Task.Delay(TimeSpan.FromSeconds(1))) != exit)
            {
                game.Refresh();
                nint handle = game.MainWindowHandle;
                if (handle == 0) continue;
                DateTimeOffset now = DateTimeOffset.UtcNow;
                bool hung = IsHungAppWindow(handle);
                if (hung && stalled is null)
                {
                    stalled = now;
                    File.AppendAllText(log, $"{now:O} Windows reports the game window unresponsive.{Environment.NewLine}");
                }
                else if (!hung && stalled is { } started)
                {
                    stalled = null;
                    File.AppendAllText(log, $"{now:O} Window responded again after {(now - started).TotalSeconds:F1} s.{Environment.NewLine}");
                }
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or InvalidOperationException
            or ArgumentException or System.ComponentModel.Win32Exception)
        {
            Debug.WriteLine("Omega window monitoring stopped. " + e.Message);
        }
    });
}
