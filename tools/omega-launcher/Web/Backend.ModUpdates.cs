using System.Text.RegularExpressions;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    private sealed record ModPin(string Id, string Name, string Script, string Variable,
        Func<bool> Installed, Func<string?> InstalledVersion, Func<Task> Install);

    private sealed record ModUpdate(string Id, string Name, string Target, bool Available);
    private ModUpdate[]? modUpdates;
    private bool updatingMods;

    private ModPin[] ModPins()
    {
        string? game = GamePath();
        string? folder = game is null ? null : Path.GetDirectoryName(game);
        ModPin[] pins =
        [
            new("trainer", "ScriptHook VI", "ScriptHookVI", "revision", () => TrainerInstalled(folder),
                () => folder is null ? null : ReadPinMarker(Path.Combine(folder, "shvi", "omega-version.txt")),
                UpdateTrainerAsync),
            new("kerosene", "Kerosene", "Kerosene", "version", () => KeroseneInstalled,
                () => KeroseneVersion, () => ChangeKeroseneAsync(remove: false)),
            new("keroseneMulti", "Kerosene Multiplayer", "KeroseneMulti", "version", () => KeroseneMultiInstalled,
                () => KeroseneMultiVersion, () => ChangeKeroseneMultiAsync(remove: false)),
            new("meritline", "Meritline", "Meritline", "version", () => MeritlineInstalled,
                () => MeritlineVersion, () => ChangeMeritlineAsync(remove: false)),
            new("coop", "4 Players Co-op", "4PlayersCoop", "version", () => CoopInstalled(folder),
                () => folder is null ? null : CoopVersion(folder), () => ChangeCoopAsync(remove: false)),
            new("viMp", "VI-MP", "ViMp", "version", () => ViMpInstalled,
                () => ReadPinMarker(ViMpVersionFile), () => ChangeViMpAsync(remove: false)),
        ];
        return PreviewMode ? pins : pins.Where(pin => pin.Id != "viMp").ToArray();
    }

    private static string? ReadPinMarker(string path)
    {
        try { return File.Exists(path) ? File.ReadAllText(path).Trim() : null; }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return null; }
    }

    private ModUpdate[] ReadModUpdates(ModPin[] pins)
    {
        if (repo is null) return [];
        var updates = new List<ModUpdate>();
        foreach (ModPin pin in pins.Where(pin => pin.Installed()))
        {
            string? script = ReadPinMarker(Path.Combine(repo, "scripts", $"Install-{pin.Script}.ps1"));
            string target = Regex.Match(script ?? "", $@"(?m)^\${pin.Variable}\s*=\s*'([0-9A-Za-z.+-]+)'").Groups[1].Value;
            if (target.Length != 0)
                updates.Add(new(pin.Id, pin.Name, target, !string.Equals(target, pin.InstalledVersion(), StringComparison.OrdinalIgnoreCase)));
        }
        return [.. updates];
    }

    private object CheckModUpdates()
    {
        modUpdates = ReadModUpdates(ModPins());
        PushState();
        return new { toast = repo is null ? "The Omega checkout is unavailable." :
            modUpdates.Any(update => update.Available) ? "Pinned mod updates are available." :
            "Installed mods match Omega’s pinned versions." };
    }

    private async Task<object?> ApplyModUpdates(string? id)
    {
        if (updatingMods || launchPending || RunnerIsRunning() || trainerPending || kerosenePending ||
            keroseneMultiPending || meritlinePending || coopPending || viMpPending)
            return new { toast = "Close the game and wait for any mod installer to finish." };
        ModPin[] pins = ModPins();
        ModUpdate[] wanted = ReadModUpdates(pins).Where(update => update.Available && (id is null || id == update.Id)).ToArray();
        if (wanted.Length == 0) return CheckModUpdates();
        updatingMods = true;
        PushState();
        var failed = new List<string>();
        try
        {
            foreach (ModUpdate update in wanted)
            {
                ModPin pin = pins.Single(pin => pin.Id == update.Id);
                await pin.Install();
                if (!string.Equals(pin.InstalledVersion(), update.Target, StringComparison.OrdinalIgnoreCase))
                    failed.Add(pin.Name);
            }
        }
        finally
        {
            updatingMods = false;
            modUpdates = ReadModUpdates(pins);
            PushState();
        }
        return new { toast = failed.Count == 0 ? "Mods updated to Omega’s pinned versions." :
            "Could not apply the pinned update for " + string.Join(", ", failed) + ". See each mod’s status." };
    }
}
