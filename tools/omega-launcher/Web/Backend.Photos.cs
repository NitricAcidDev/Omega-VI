using System.Diagnostics;

namespace OmegaLauncher.Web;

internal sealed partial class Backend
{
    internal static bool PhotosEnabled => Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_PHOTOS") != "0";

    private sealed record PhotoItem(string Id, string Name, string Album, DateTime Taken, string Path, string Mime);
    private Dictionary<string, PhotoItem> photoItems = [];
    private int photoScan;

    private (string Root, bool Albums) PhotoFolder()
    {
        string? custom = fileValues.GetValueOrDefault("OMEGA_PHOTOS_DIR");
        if (!string.IsNullOrWhiteSpace(custom))
            return (Path.GetFullPath(custom), false);
        string pictures = Environment.GetFolderPath(Environment.SpecialFolder.MyPictures);
        if (string.IsNullOrWhiteSpace(pictures))
            pictures = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Pictures");
        return (Path.Combine(pictures, "Omega VI"), true);
    }

    private async Task<object?> ListPhotos()
    {
        if (!PhotosEnabled) return null;
        var (root, albums) = PhotoFolder();
        int scan = ++photoScan;
        var photos = await Task.Run(() =>
        {
            var result = new List<PhotoItem>();
            if (!Directory.Exists(root)) return result;
            void ReadAlbum(string folder, string album)
            {
                var options = new EnumerationOptions { IgnoreInaccessible = true, AttributesToSkip = FileAttributes.ReparsePoint };
                foreach (var file in new DirectoryInfo(folder).EnumerateFiles("*", options))
                {
                    string? mime = file.Extension.ToLowerInvariant() switch
                    {
                        ".png" => "image/png",
                        ".jpg" or ".jpeg" => "image/jpeg",
                        _ => null,
                    };
                    if (mime is not null && file.Length > 0)
                        result.Add(new(Guid.NewGuid().ToString("N"), file.Name, album, file.LastWriteTimeUtc, file.FullName, mime));
                }
            }
            ReadAlbum(root, "");
            if (albums)
            {
                var options = new EnumerationOptions { IgnoreInaccessible = true, AttributesToSkip = FileAttributes.ReparsePoint };
                foreach (var folder in new DirectoryInfo(root).EnumerateDirectories("*", options))
                    ReadAlbum(folder.FullName, folder.Name);
            }
            return result.OrderByDescending(photo => photo.Taken).ThenBy(photo => photo.Name).ToList();
        });
        if (scan != photoScan) return null;
        photoItems = photos.ToDictionary(photo => photo.Id);
        return new { root, photos = photos.Select(photo => new { photo.Id, photo.Name, photo.Album, photo.Taken }) };
    }

    internal (Stream Stream, string Mime)? PhotoImage(string id)
    {
        if (!PhotosEnabled || !photoItems.TryGetValue(id, out var photo)) return null;
        try
        {
            return (File.Open(photo.Path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete), photo.Mime);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return null;
        }
    }

    private object? OpenPhoto(string id)
    {
        if (!PhotosEnabled || !photoItems.TryGetValue(id, out var photo)) return null;
        if (!File.Exists(photo.Path)) return new { toast = "This photo is no longer in the folder. Refresh the gallery." };
        Process.Start(new ProcessStartInfo(photo.Path) { UseShellExecute = true })?.Dispose();
        return null;
    }

    private object? OpenPhotosFolder()
    {
        if (!PhotosEnabled) return null;
        var (folder, _) = PhotoFolder();
        Directory.CreateDirectory(folder);
        Process.Start(new ProcessStartInfo(folder) { UseShellExecute = true })?.Dispose();
        return null;
    }
}
