using System.Globalization;
using static OmegaLauncher.Launcher;

namespace OmegaLauncher.Web;

/// Save backups on the Saves page: the saves of each play time category are copied to save-backups\ in the
/// player profile's folder before each start, and can be put back. The file work is in SaveBackups.cs.
internal sealed partial class Backend
{
    /// Longer than this and the game starts without waiting for the copy.
    private static readonly TimeSpan SaveBackupWait = TimeSpan.FromSeconds(20);

    private bool backingUpSaves;
    private object[] saveBackupRows = [], autosaveRows = [];
    private bool watchingAutosaves;
    private int saveBackupScan;

    /// Set while the saves are being swapped: nothing may start or install, nor the window close.
    internal bool RestoringSaves { get; private set; }

    private static string SaveBackupFolder => Path.Combine(PlayerProfiles.Root, "save-backups");

    private static string AutosaveFolder => Path.Combine(PlayerProfiles.Root, "autosaves");

    private static SaveBackups SaveBackupStore() => SaveStore(SaveBackupFolder);
    private static SaveBackups AutosaveStore() => SaveStore(AutosaveFolder);

    private static SaveBackups SaveStore(string folder) => new(folder,
        [.. PlaytimeCategories(PlayerProfiles.Data).Select(c => new SaveCategory(c.key, c.label, c.root))],
        FullVersionLabel(BuiltVersion, BuiltCommit));

    private object SaveBackupsState() => new
    {
        entries = saveBackupRows,
        autosaves = autosaveRows,
        busy = backingUpSaves || RestoringSaves,
        restoring = RestoringSaves,
        canRestore = LaunchIdle && !updatingMods && !backingUpSaves && !RunnerIsRunning(),
    };

    /// Reads the list again off the UI thread; State() is asked for too often to read it there.
    private async Task RefreshSaveBackups(bool recover = false)
    {
        int scan = ++saveBackupScan;
        try
        {
            bool idle = recover && !RunnerIsRunning();
            var store = SaveBackupStore();
            var (found, autosaves) = await Task.Run(() =>
            {
                if (idle) store.RecoverInterrupted();
                return (store.List(), AutosaveStore().List());
            });
            if (scan != saveBackupScan) return;
            saveBackupRows = [.. found.Select(backup => new
            {
                id = backup.Id,
                mode = backup.Manifest.Category,
                modeLabel = SaveCategoryLabel(backup),
                date = SaveBackupDate(backup),
                save = backup.Manifest.SaveName,
                reason = backup.Manifest.Reason switch
                {
                    SaveBackups.Manual => "Manual",
                    SaveBackups.BeforeRestore => "Before restore",
                    _ => "Before playing",
                },
                size = (backup.Size / 1048576.0).ToString("0.0", CultureInfo.InvariantCulture) + " MB",
            })];
            autosaveRows = [.. autosaves.Select(copy => new
            {
                id = copy.Id,
                mode = copy.Manifest.Category,
                modeLabel = SaveCategoryLabel(copy),
                date = AutosaveDate(copy),
                save = copy.Manifest.SaveName,
            })];
            PushState();
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    private static string SaveCategoryLabel(SaveBackup backup) =>
        PlaytimeCategories(PlayerProfiles.Data).First(c => c.key == backup.Manifest.Category).label;

    private static string SaveBackupDate(SaveBackup backup) =>
        backup.Manifest.Time.LocalDateTime.ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture);

    /// When the game wrote the autosave; the copy's own time if its header has none.
    private static string AutosaveDate(SaveBackup copy) => copy.Manifest.SavedAt > 0
        ? DateTimeOffset.FromUnixTimeSeconds(copy.Manifest.SavedAt).LocalDateTime.ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture)
        : SaveBackupDate(copy);

    /// The game has one autosave and replaces it, so each new one is copied while this window is
    /// open, whoever started the game. A look costs a few folder listings; a file is only read when
    /// there is a new autosave.
    private async Task WatchAutosaves()
    {
        if (watchingAutosaves) return;
        watchingAutosaves = true;
        var store = AutosaveStore();
        int failures = 0;
        while (!window.IsDisposed)
        {
            if (settings.KeepAutosavesOn && !RestoringSaves)
            {
                try
                {
                    var round = await Task.Run(store.KeepNewAutosaves);
                    if (window.IsDisposed) return;
                    // One failure is the game writing at that moment; the next look gets it.
                    failures = round.Errors.Count > 0 ? failures + 1 : 0;
                    if (failures == 10)
                        window.Emit("toast", "Could not copy the latest autosave. " + string.Join(" ", round.Errors));
                    if (round.Created.Count > 0) _ = RefreshSaveBackups();
                }
                catch (Exception e) { System.Diagnostics.Trace.TraceWarning("Could not copy an autosave: {0}", e.Message); }
            }
            await Task.Delay(TimeSpan.FromSeconds(3));
        }
    }

    /// Before each start. Whatever goes wrong is a message, never a reason not to play.
    private async Task BackUpBeforePlaying()
    {
        if (!settings.SaveBackupsOn || RestoringSaves) return;
        var stop = new CancellationTokenSource();
        try
        {
            var store = SaveBackupStore();
            var round = await Task.Run(() => store.BackUpAll(SaveBackups.Automatic, stop.Token)).WaitAsync(SaveBackupWait);
            if (round.Errors.Count > 0)
                window.Emit("toast", "Could not back up every save before playing. " + string.Join(" ", round.Errors));
            if (round.Created.Count > 0) _ = RefreshSaveBackups();
        }
        catch (TimeoutException)
        {
            stop.Cancel();
            window.Emit("toast", "Backing up your saves took too long, so the game starts without a new backup.");
        }
        catch (Exception e)
        {
            window.Emit("toast", "Could not back up your saves before playing. " + e.Message);
        }
    }

    private async Task<object?> BackUpSavesNow()
    {
        if (backingUpSaves || RestoringSaves) return new { toast = "Wait for the current backup or restore to finish." };
        backingUpSaves = true;
        PushState();
        try
        {
            var store = SaveBackupStore();
            var round = await Task.Run(() => store.BackUpAll(SaveBackups.Manual));
            await RefreshSaveBackups();
            string made = string.Join(", ", round.Created.Select(SaveCategoryLabel));
            if (round.Errors.Count > 0)
                return new { toast = (made.Length > 0 ? $"Backed up: {made}. " : "") + "Not backed up: " + string.Join(" ", round.Errors) };
            return new
            {
                toast = made.Length > 0 ? $"Backed up: {made}."
                    : round.Unchanged.Count > 0 ? "Your saves have not changed since your last manual backup."
                    : "There are no saves to back up yet.",
            };
        }
        finally
        {
            backingUpSaves = false;
            PushState();
        }
    }

    /// Why saves cannot be replaced now, or null when they can.
    private string? CannotRestoreSaves()
    {
        if (backingUpSaves || RestoringSaves) return "Wait for the current backup or restore to finish.";
        if (launchPending || RunnerIsRunning()) return "Close the game or wait for the warm-up to finish before restoring saves.";
        if (!LaunchIdle || updatingMods) return "Wait for the current install to finish before restoring saves.";
        // Either window can start the game on its own.
        if (RevivedLauncherRunning() || ViMpClientRunning()) return "Close ReVIvedMP and VI-MP before restoring saves.";
        return null;
    }

    private static bool ViMpClientRunning()
    {
        var clients = System.Diagnostics.Process.GetProcessesByName("vimp");
        foreach (var client in clients) client.Dispose();
        return clients.Length > 0;
    }

    private object AskRestoreSaves(string id, bool autosave = false)
    {
        if (CannotRestoreSaves() is { } reason) return new { toast = reason };
        if (autosave) return AskRestoreAutosave(id);
        if (SaveBackupStore().List().FirstOrDefault(found => found.Id == id) is not { } backup)
        {
            _ = RefreshSaveBackups();
            return new { toast = "That backup is missing or damaged." };
        }
        string label = SaveCategoryLabel(backup);
        string latest = backup.Manifest.SaveName is { } name ? $" Its latest save is \"{name}\"" +
            (backup.Manifest.SavedAt > 0 ? $", saved {DateTimeOffset.FromUnixTimeSeconds(backup.Manifest.SavedAt).LocalDateTime.ToString("d MMM yyyy, HH:mm", CultureInfo.InvariantCulture)}." : ".") : "";
        return new
        {
            confirm = new
            {
                title = $"Restore {label} saves?",
                text = $"This replaces every current {label} save with the backup from {SaveBackupDate(backup)}.{latest} Your current saves are backed up first.",
                yes = "Restore",
                no = "Cancel",
                cmd = "saveBackupRestoreGo",
                args = new { id },
            },
        };
    }

    private object AskRestoreAutosave(string id)
    {
        if (AutosaveStore().List().FirstOrDefault(found => found.Id == id) is not { } copy)
        {
            _ = RefreshSaveBackups();
            return new { toast = "That autosave is missing or damaged." };
        }
        string name = copy.Manifest.SaveName is { } saved ? $" \"{saved}\"" : "";
        return new
        {
            confirm = new
            {
                title = "Restore this autosave?",
                text = $"This replaces the current {SaveCategoryLabel(copy)} autosave with{name} from {AutosaveDate(copy)}. Your other saves stay as they are, and all current saves are backed up first.",
                yes = "Restore",
                no = "Cancel",
                cmd = "autosaveRestoreGo",
                args = new { id },
            },
        };
    }

    private async Task<object?> RestoreSaves(string id, bool autosave = false)
    {
        // Asked again: a game or an install may have started while the dialog was open.
        if (CannotRestoreSaves() is { } reason) return new { toast = reason };
        RestoringSaves = true;
        PushState();
        try
        {
            var store = SaveBackupStore();
            if (autosave)
            {
                var copy = await Task.Run(() => AutosaveStore().RestoreAutosave(id, store));
                return new { toast = $"Autosave from {AutosaveDate(copy)} restored. Choose it under Load game: Continue may open a newer save." };
            }
            var backup = await Task.Run(() => store.Restore(id));
            return new { toast = $"{SaveCategoryLabel(backup)} saves from {SaveBackupDate(backup)} restored. The saves from before are in the list as Before restore." };
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return new { toast = e.Message };
        }
        finally
        {
            RestoringSaves = false;
            await RefreshSaveBackups();
            PushState();
        }
    }
}
