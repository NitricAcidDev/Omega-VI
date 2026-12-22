using System.Diagnostics;
using System.Text;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Runs a mod's install script from the copy inside the launcher (ModScripts), so installs work the
/// same in the standalone launcher and in a checkout.
internal sealed partial class Backend
{
    private sealed record ModInstallResult(bool Ok, string? Reason)
    {
        /// A card's failure line: what failed, why, and where the full log is.
        internal string Failure(string what, string log) => $"{what}{(Reason is null ? "" : " " + Reason)} See {log} in Open logs.";
    }

    private static async Task<ModInstallResult> RunModInstallerAsync(string script, string logName,
        IEnumerable<string> switches, string? releaseVersion = null)
    {
        Directory.CreateDirectory(StateDir);
        var folder = Directory.CreateTempSubdirectory("omega-mod-install-");
        try
        {
            ModScripts.Unpack(typeof(Backend).Assembly, folder.FullName);
            string file = Path.Combine(folder.FullName, script);
            if (!File.Exists(file)) throw new IOException($"The launcher is missing {script}.");
            var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "WindowsPowerShell", "v1.0", "powershell.exe"))
            {
                WorkingDirectory = StateDir, UseShellExecute = false, CreateNoWindow = true,
                RedirectStandardOutput = true, RedirectStandardError = true,
                StandardOutputEncoding = Encoding.UTF8, StandardErrorEncoding = Encoding.UTF8,
            };
            // A launcher started from PowerShell 7 hands down module folders Windows PowerShell cannot use.
            start.Environment.Remove("PSModulePath");
            start.Environment[ModScripts.ScriptVariable] = file;
            foreach (string argument in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned",
                "-Command", ModScripts.Command(switches, releaseVersion) })
                start.ArgumentList.Add(argument);
            using var installer = Process.Start(start) ?? throw new IOException("Could not start the installer.");
            var output = installer.StandardOutput.ReadToEndAsync();
            var errors = installer.StandardError.ReadToEndAsync();
            await Task.WhenAll(output, errors, installer.WaitForExitAsync());
            File.WriteAllText(Path.Combine(StateDir, logName), output.Result + Environment.NewLine + errors.Result);
            return new(installer.ExitCode == 0, ModScripts.Reason(errors.Result));
        }
        finally
        {
            try { folder.Delete(recursive: true); }
            catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
        }
    }

    private string? ReleaseToInstall(string id, string? installed) =>
        ModScripts.ReleaseToInstall(installed, modUpdates?.FirstOrDefault(update => update.Id == id)?.Target);
}
