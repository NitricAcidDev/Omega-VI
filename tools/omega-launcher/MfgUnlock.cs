using System.Diagnostics;

namespace OmegaLauncher;

/// The switch for multi frame generation on RTX 20, 30 and 40: the runner loads
/// the MFG-Unlocker that its runtimes put in mfg\ when LARP_MFG_UNLOCKER names it.
internal static class MfgUnlock
{
    internal const string Key = "OMEGA_MFG_UNLOCK";

    internal static void Apply(ProcessStartInfo start, string slot, IReadOnlyDictionary<string, string> settings)
    {
        start.Environment.Remove("LARP_MFG_UNLOCKER");
        string dll = Path.Combine(slot, "mfg", "MFGUnlocker.dll");
        if (settings.GetValueOrDefault(Key) == "1" && File.Exists(dll))
            start.Environment["LARP_MFG_UNLOCKER"] = dll;
    }
}
