using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// The Developer tools card on About, shown only by the developer launcher (DeveloperLauncher.cs).
internal sealed partial class Backend
{
    private object? DeveloperInfo()
    {
        if (!IsDeveloper) return null;
        string? branch = Git("rev-parse", "--abbrev-ref", "HEAD");
        string? commit = Git("log", "-1", "--format=%h %cd", "--date=format:%d %b %Y %H:%M");
        return new { checkout = repo, source = branch is null || commit is null ? null : $"{(branch == "HEAD" ? "no branch" : branch)} · {commit}" };
    }

    private object? OpenDevTools()
    {
        if (IsDeveloper) window.OpenDevTools();
        return null;
    }
}
