namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private static string CustomModsFolder => Path.Combine(OmegaPaths.Root, "custom-mods");

    private static object? CustomModsState()
    {
        if (!Launcher.PreviewMode) return null;

        try
        {
            string[] names = !Directory.Exists(CustomModsFolder) ? [] :
                Directory.EnumerateFiles(CustomModsFolder)
                    .Where(path => Path.GetExtension(path) is string ext &&
                        (ext.Equals(".asi", StringComparison.OrdinalIgnoreCase) ||
                         ext.Equals(".dll", StringComparison.OrdinalIgnoreCase)))
                    .Select(Path.GetFileName)
                    .OfType<string>()
                    .Order(StringComparer.OrdinalIgnoreCase)
                    .ToArray();
            return new { names, error = "" };
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException)
        {
            return new { names = Array.Empty<string>(), error = "Could not read the custom mods folder. " + error.Message };
        }
    }
}
