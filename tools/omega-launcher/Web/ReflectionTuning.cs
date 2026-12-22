namespace OmegaLauncher.Web;

/// Omega's ray-traced reflection tuning and its longer history: off unless chosen since
/// 22 December 2026. Until then an empty value meant on, and launchers saved it that way.
/// Every choice is now saved as "0" or "1", so an empty one can only come from an older launcher.
internal static class ReflectionTuning
{
    internal static readonly string[] Keys =
    [
        "OMEGA_ENV_OMEGA_RT_DENOISE",
        "OMEGA_ENV_OMEGA_RT_DENOISE_HISTORY",
    ];

    /// A saved value as it was meant: an older launcher's empty choice stays on.
    internal static string Saved(string key, string value) =>
        value.Length == 0 && Keys.Contains(key) ? "1" : value;

    /// The value in effect. A key that was never saved follows the default, off.
    internal static string Current(string key, string? saved) =>
        string.IsNullOrEmpty(saved) ? Keys.Contains(key) ? "0" : "" : saved;

    /// What a built-in preset saves: Omega Quality turns the tuning on, Omega FPS turns it off.
    internal static string Preset(string key, bool fps) => fps ? "0" : Keys.Contains(key) ? "1" : "";
}
