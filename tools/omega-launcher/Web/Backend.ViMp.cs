using System.Diagnostics;
using System.Globalization;
using System.Net;
using System.Net.Sockets;
using System.Reflection.PortableExecutable;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string ViMpRoot => Path.Combine(VodkaRoot, "vi-mp");
    private static string ViMpMods => Path.Combine(ViMpRoot, "mods");
    private static string ViMpData => Path.Combine(ViMpRoot, "data");
    private static string ViMpClient => Path.Combine(ViMpRoot, "vimp.exe");
    private static string ViMpVersionFile => Path.Combine(ViMpRoot, "version.txt");

    private static bool ViMpInstalled =>
        File.Exists(ViMpVersionFile) && File.Exists(ViMpClient) &&
        File.Exists(Path.Combine(ViMpMods, "ViceHook.dll")) &&
        File.Exists(Path.Combine(ViMpMods, "vimp.asi"));

    private bool viMpPending;
    private string? viMpMessage;

    private object? ViMpState()
    {
        if (!PreviewMode) return null;
        bool installed = ViMpInstalled;
        string? version = null;
        try { if (installed) version = File.ReadAllText(ViMpVersionFile).Trim(); }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        return new
        {
            pending = viMpPending,
            installed,
            version,
            canChange = repo is not null && LaunchIdle,
            canLaunch = installed && LaunchIdle && GamePath() is not null && VodkaRunner() is not null,
            text = viMpPending ? "Changing the VI-MP installation…"
                : viMpMessage ?? (installed ? "Enter a server address to start VI-MP freeroam."
                    : "Install the VI-MP client to join a server."),
        };
    }

    private async Task ChangeViMpAsync(bool remove)
    {
        if (repo is null || !LaunchIdle) return;
        if (RunnerIsRunning())
        {
            viMpMessage = "Close the game before changing VI-MP.";
            PushState();
            return;
        }
        viMpPending = true;
        viMpMessage = null;
        PushState();
        try
        {
            Directory.CreateDirectory(StateDir);
            var start = new ProcessStartInfo("powershell.exe")
            {
                WorkingDirectory = repo, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
            };
            foreach (string argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy",
                "RemoteSigned", "-File", Path.Combine(repo, "scripts", "Install-ViMp.ps1") })
                start.ArgumentList.Add(argument);
            if (remove) start.ArgumentList.Add("-Remove");
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(Path.Combine(StateDir, "vi-mp.log"), output.Result + Environment.NewLine + errors.Result);
            viMpMessage = installer.ExitCode == 0
                ? (remove ? "VI-MP removed. Freeroam data was kept." : "VI-MP installed. Enter a server address to play.")
                : "Could not change VI-MP. See vi-mp.log in Open logs.";
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception)
        {
            viMpMessage = "Could not change VI-MP. " + e.Message;
        }
        finally
        {
            viMpPending = false;
            PushState();
        }
    }

    // vimp.asi takes DNS or IPv4 with an optional port, and bare IPv6 on its default port.
    private static bool ValidViMpServer(string server)
    {
        if (server.Length is 0 or > 253 || server.Any(c => c > 127 || char.IsWhiteSpace(c) || char.IsControl(c)))
            return false;
        int colon = server.IndexOf(':');
        if (colon >= 0 && colon != server.LastIndexOf(':'))
            return IPAddress.TryParse(server, out var ip) && ip.AddressFamily == AddressFamily.InterNetworkV6
                && server.All(c => char.IsAsciiHexDigit(c) || c is ':' or '.');
        string host = colon < 0 ? server : server[..colon];
        return Uri.CheckHostName(host) is UriHostNameType.Dns or UriHostNameType.IPv4 &&
            (colon < 0 || ushort.TryParse(server.AsSpan(colon + 1), NumberStyles.None, CultureInfo.InvariantCulture, out ushort port)
                && port != 0);
    }

    private object? LaunchViMp(string address)
    {
        if (!ViMpInstalled) return new { toast = "Install VI-MP before starting a session." };
        string server = address.Trim();
        if (!ValidViMpServer(server))
            return new { toast = "Enter a hostname or IP address. For a custom port, use hostname:port." };
        try
        {
            if (GamePath() is not { } exe) return new { toast = "Choose the game folder first." };
            using var image = new PEReader(File.OpenRead(exe));
            if (image.PEHeaders.CoffHeader.TimeDateStamp != 1794606036)
                return new { toast = "VI-MP requires Xbox Series game build 1.0.2.1." };
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or BadImageFormatException)
        {
            return new { toast = "Could not verify the game build for VI-MP." };
        }
        return LaunchVodka(shadersOnly: false, viMpServer: server);
    }
}
