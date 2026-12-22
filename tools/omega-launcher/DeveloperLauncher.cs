namespace OmegaLauncher;

/// The developer launcher is the launcher inside a Git checkout of Omega, usually
/// `target\omega-launcher`. Where the EXE sits decides it, not how it was built: a Stable or
/// Nightly update replaces the EXE with the published one in the same place, and it has to stay
/// the developer launcher. Downloaded launchers and an unpacked source ZIP have no `.git`.
internal static class DeveloperLauncher
{
    internal static bool RunsFrom(string? checkout) =>
        checkout is not null && Path.Combine(checkout, ".git") is var git && (Directory.Exists(git) || File.Exists(git));
}
