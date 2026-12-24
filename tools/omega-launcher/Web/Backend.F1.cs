using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The classic keys' file (bindings.ini). Its keys are changed in F1 where the classic keys still run.
internal sealed partial class Backend
{
    private static string? TestFolder() =>
        Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_DARNER_FILE") is { Length: > 0 } test ? Path.GetDirectoryName(Path.GetFullPath(test)) : null;

    private static string BindingsFile() => Path.Combine(ProfileRunnerSettings, "bindings.ini");
}
