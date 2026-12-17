namespace OmegaLauncher;

// The launcher's OmegaPaths (Storage.cs) needs the rest of the launcher; the checks only need the root.
internal static class OmegaPaths
{
    internal static string Root => Path.Combine(Path.GetTempPath(), "omega-mod-folder-tests-unused");
}
