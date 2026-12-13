namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static bool CoopInstalled(string? gameDirectory) => gameDirectory is not null
        && File.Exists(Path.Combine(gameDirectory, "shvi", "omega-coop.txt"))
        && File.Exists(Path.Combine(gameDirectory, "shvi", "shvi_core.dll"))
        && ModFilePresent(CoopPlugin(gameDirectory));

}
