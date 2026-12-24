using System.Diagnostics;
using System.IO.Compression;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace OmegaLauncher;

internal static class RunnerPackage
{
    internal const string FileName = "Omega Runner NG.zip";
    /// Omega-RunnerNG-V&lt;commit count&gt;+&lt;commit&gt; or Omega-RunnerNG-V&lt;release&gt; (-2, -3... when
    /// taken), and v063-&lt;hash&gt;-&lt;id&gt; from before these names. Matches scripts/lib/RunnerBuild.ps1.
    internal const string SlotNamePattern = @"\A(?:v063-[a-f0-9]{16}-[a-f0-9]{8}|Omega-RunnerNG-V(?:[0-9]{1,8}\+[a-f0-9]{7,12}|[0-9]{1,4}(?:\.[0-9]{1,4}){2})(?:-[0-9]{1,4})?)\z";
    internal static string Root => Path.Combine(OmegaPaths.Root, RunnerFolder.Name);
    /// The folder the player chose for it, if any: Root is then a link to that folder.
    internal static RunnerFolder Folder => new(Root, StorageLocation.Current);
    private static readonly string[] CoreFiles = ["omega.exe", "graphics.tsv", "LICENSE",
        "licenses/D3D12MA-LICENSE.txt", "licenses/D3D12MA-NOTICES.txt", "licenses/CREDITS.txt"];
    private static readonly string[] SafeExitFiles = ["builtin-mods/SafeExit.dll", "builtin-mods/SafeExit-LICENSE.txt"];
    private const long MaxCoreFile = 256L * 1024 * 1024;
    private const int MaxPackageEntries = 512;
    // The manifest has a relative filename and a SHA-256 digest for every entry.
    private const int MaxManifestBytes = MaxPackageEntries * 192;
    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);
    private sealed record Package(string Build, Dictionary<string, string> Files, int ShaderCacheRevision = 0,
        int Number = 0, string? Commit = null, string? Version = null);
    internal sealed record ShaderCacheBuild(int ShaderCacheRevision, bool ShaderCacheUpdate);

    internal static string DisplayVersion(string runner)
    {
        string slot = Path.GetFileName(Path.GetDirectoryName(runner)) ?? "";
        string? version = null;
        try
        {
            if (Version.TryParse(FileVersionInfo.GetVersionInfo(runner).ProductVersion, out var product))
                version = product is { Build: >= 0, Revision: 0 } ? product.ToString(3) : product.ToString();
        }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException or System.ComponentModel.Win32Exception) { }

        // Stable names the release only, Nightly the commit.
        if (Launcher.ShowsRelease) return version is not null ? $"Omega-RunnerNG-V{version}" : "Version unavailable";
        if (!Regex.IsMatch(slot, SlotNamePattern)) return "Version unavailable";
        // A folder from before the new names only has the build hash in it.
        var old = Regex.Match(slot, @"\Av063-([a-f0-9]{7})");
        return old.Success ? "Nightly build " + old.Groups[1].Value : slot;
    }

    internal static ShaderCacheBuild? ReadShaderCacheBuild(string runner)
    {
        if (!File.Exists(runner)) return null;
        var manifest = Path.Combine(Path.GetDirectoryName(runner)!, "installed.json");
        if (!File.Exists(manifest)) return new(0, false);
        try
        {
            return JsonSerializer.Deserialize<ShaderCacheBuild>(File.ReadAllText(manifest), Json);
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or JsonException) { return null; }
    }

    internal static void Install(string packagePath, string logPath, Func<bool> gameRunning, Action? activateLauncher = null)
    {
        Folder.Ensure();
        using var lease = new FileStream(Path.Combine(Root, "package-install.lock"), FileMode.OpenOrCreate,
            FileAccess.Write, FileShare.None);
        string selection = Path.Combine(Root, "current.txt");
        string? previous = File.Exists(selection) ? File.ReadAllText(selection) : null;
        string id = Guid.NewGuid().ToString("N");
        string stage = Path.Combine(Root, ".install-" + id);
        string pending = Path.Combine(Root, id + ".txt");
        string? slot = null;
        try
        {
            if (gameRunning()) throw new InvalidOperationException("Close the game before installing the runner.");
            Directory.CreateDirectory(stage);
            var package = Extract(packagePath, stage);
            var (build, shaderCacheRevision) = (package.Build, package.ShaderCacheRevision);
            ShaderCacheBuild? oldCache = previous?.Trim() is { } oldSlot &&
                Regex.IsMatch(oldSlot, SlotNamePattern)
                ? ReadShaderCacheBuild(Path.Combine(Root, oldSlot, "omega.exe")) : null;
            bool shaderCacheUpdate = oldCache is not null && (shaderCacheRevision > oldCache.ShaderCacheRevision ||
                (shaderCacheRevision == oldCache.ShaderCacheRevision && oldCache.ShaderCacheUpdate));
            InstallRuntimes(stage, logPath);

            var files = Directory.EnumerateFiles(stage, "*", SearchOption.AllDirectories).Select(file => new
            {
                name = Path.GetRelativePath(stage, file),
                hash = Hash(file),
            }).ToArray();
            File.WriteAllText(Path.Combine(stage, "installed.json"),
                JsonSerializer.Serialize(new { signature = build + "-release", files, shaderCacheRevision, shaderCacheUpdate }, Json));
            if (gameRunning() || previous != (File.Exists(selection) ? File.ReadAllText(selection) : null))
                throw new InvalidOperationException("The game started or another installer changed the runner. Close the game and try again.");

            string version = NewSlotName(package, id);
            string target = Path.Combine(Root, version);
            Directory.Move(stage, target);
            slot = target;
            File.WriteAllText(pending, version);
            File.Move(pending, selection, overwrite: true);
            // Keep a usable selected slot even if restoring the old pointer fails.
            slot = null;
            try { activateLauncher?.Invoke(); }
            catch
            {
                if (previous is null) File.Delete(selection);
                else
                {
                    File.WriteAllText(pending, previous);
                    File.Move(pending, selection, overwrite: true);
                }
                slot = target;
                throw;
            }
        }
        finally
        {
            DeleteStaging(stage);
            if (slot is not null) DeleteStaging(slot);
            if (File.Exists(pending)) File.Delete(pending);
        }
    }

    /// A package without the commit is from a release whose launcher only knows the old names, and
    /// that launcher may be the one installed with it, so it keeps them.
    private static string NewSlotName(Package package, string id)
    {
        if (package.Commit is not { } commit || package.Number <= 0 || !Regex.IsMatch(commit, @"\A[a-f0-9]{7,12}\z"))
            return $"v063-{package.Build}-{id[..8]}";
        string name = !Launcher.OnNightly && package.Version is { } release &&
            Regex.IsMatch(release, @"\A[0-9]{1,4}(\.[0-9]{1,4}){2}\z")
            ? $"Omega-RunnerNG-V{release}" : $"Omega-RunnerNG-V{package.Number}+{commit}";
        string free = name;
        for (int i = 2; Path.Exists(Path.Combine(Root, free)); i++) free = $"{name}-{i}";
        return free;
    }

    private static Package Extract(string path, string stage)
    {
        if (new FileInfo(path).Length > MaxCoreFile)
            throw new InvalidDataException("The runner package is too large.");
        using var archive = ZipFile.OpenRead(path);
        if (archive.Entries.Count <= CoreFiles.Length || archive.Entries.Count > MaxPackageEntries ||
            archive.Entries.Any(e => e.Length < 0 || e.Length > MaxCoreFile) ||
            archive.Entries.Sum(e => e.Length) > 512L * 1024 * 1024)
            throw new InvalidDataException("Choose an Omega Runner NG package from the project releases.");
        var entries = new Dictionary<string, ZipArchiveEntry>(StringComparer.Ordinal);
        foreach (var entry in archive.Entries)
            if (!entries.TryAdd(entry.FullName, entry))
                throw new InvalidDataException("The runner package contains a duplicate entry.");
        if (!entries.TryGetValue("package.json", out var manifest) || manifest.Length > MaxManifestBytes)
            throw new InvalidDataException("The runner package has no valid manifest.");
        using var input = manifest.Open();
        var package = JsonSerializer.Deserialize<Package>(input, Json);
        string[] requiredFiles = entries.Keys.Any(SafeExitFiles.Contains) ? [.. CoreFiles, .. SafeExitFiles] : CoreFiles;
        requiredFiles = [.. requiredFiles, .. entries.Keys.Where(name => Regex.IsMatch(name,
            @"\Ashader-replace/(?:nvidia-od/)?[a-f0-9]{16}\.(?:compute|pixel|vertex|mesh)\.(?:dxil|views|interface|cbvs|srvs|tsrvs|tuavs)\z"))];
        if (package?.Build is not { } build || !Regex.IsMatch(build, @"\A[a-f0-9]{16}\z") ||
            package.ShaderCacheRevision < 0 || package.Files is null || package.Files.Count != requiredFiles.Length || entries.Count != requiredFiles.Length + 1)
            throw new InvalidDataException("The runner package has an invalid version or file list.");

        // Only known relative paths can be written. Older releases had no bundled mod.
        foreach (string name in requiredFiles)
        {
            if (!entries.TryGetValue(name, out var entry) || entry.Length <= 0 || entry.Length > MaxCoreFile ||
                !package.Files.TryGetValue(name, out string? expected) || expected is null ||
                !Regex.IsMatch(expected, @"\A[0-9a-fA-F]{64}\z"))
                throw new InvalidDataException($"The runner package has an invalid {name} entry.");
            string output = Path.Combine(stage, name);
            Directory.CreateDirectory(Path.GetDirectoryName(output)!);
            using (var contents = entry.Open())
            using (var target = File.Open(output, FileMode.CreateNew, FileAccess.Write))
            {
                byte[] buffer = new byte[64 * 1024];
                long size = 0;
                int read;
                while ((read = contents.Read(buffer)) != 0)
                {
                    size += read;
                    if (size > entry.Length) throw new InvalidDataException($"Invalid size for {name}.");
                    target.Write(buffer, 0, read);
                }
                if (size != entry.Length) throw new InvalidDataException($"Incomplete file: {name}.");
            }
            if (!Hash(output).Equals(expected, StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException($"The checksum did not match for {name}. Download the package again.");
        }
        return package;
    }

    internal static void Verify(string runner)
    {
        string root = Path.GetDirectoryName(runner)!;
        using var file = File.OpenRead(Path.Combine(root, "installed.json"));
        using var manifest = JsonDocument.Parse(file);
        var checkedFiles = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        string prefix = Path.TrimEndingDirectorySeparator(root) + Path.DirectorySeparatorChar;
        foreach (var entry in manifest.RootElement.GetProperty("files").EnumerateArray())
        {
            string name = entry.GetProperty("name").GetString() ?? "";
            string destination = Path.GetFullPath(Path.Combine(root, name));
            if (name.Contains(':') || !destination.StartsWith(prefix, StringComparison.OrdinalIgnoreCase) ||
                !File.Exists(destination) || !Hash(destination).Equals(entry.GetProperty("hash").GetString(), StringComparison.OrdinalIgnoreCase))
                throw new InvalidDataException($"A runner file is missing or changed: {name}");
            checkedFiles.Add(name.Replace('/', '\\'));
        }
        foreach (string required in new[] { "omega.exe", "graphics.tsv", "SDL3.dll", "D3D12\\D3D12Core.dll",
            "streamline\\sl.interposer.dll", "streamline\\sl.common.dll" })
            if (!checkedFiles.Contains(required)) throw new InvalidDataException($"The runner manifest is missing {required}.");
    }

    private static string Hash(string path)
    {
        using var file = File.OpenRead(path);
        return Convert.ToHexString(SHA256.HashData(file));
    }

    private static void InstallRuntimes(string stage, string logPath)
    {
        using var resource = typeof(RunnerPackage).Assembly.GetManifestResourceStream("runner-runtimes.ps1")
            ?? throw new IOException("This launcher is missing its runner runtime installer.");
        string script = Path.Combine(stage, "runner-runtimes.ps1");
        using (var file = File.Open(script, FileMode.CreateNew, FileAccess.Write)) resource.CopyTo(file);
        var start = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "WindowsPowerShell", "v1.0", "powershell.exe"))
        {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
        };
        // Windows PowerShell must find its own modules even when launched from PowerShell 7.
        start.Environment.Remove("PSModulePath");
        foreach (string arg in new[] { "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-File",
            script, "-Destination", stage }) start.ArgumentList.Add(arg);
        using var process = Process.Start(start) ?? throw new IOException("Windows PowerShell could not start.");
        var output = process.StandardOutput.ReadToEndAsync();
        var errors = process.StandardError.ReadToEndAsync();
        if (!process.WaitForExit(600_000))
        {
            process.Kill(entireProcessTree: true);
            throw new IOException("Runtime downloads timed out. Check your connection and try again.");
        }
        File.WriteAllText(logPath, output.GetAwaiter().GetResult() + errors.GetAwaiter().GetResult());
        if (process.ExitCode != 0)
            throw new IOException("A runner runtime could not be downloaded or verified. Open the setup log for details.");
        File.Delete(script);
        if (!File.Exists(Path.Combine(stage, "SDL3.dll")) ||
            !File.Exists(Path.Combine(stage, "D3D12", "D3D12Core.dll")) ||
            !Launcher.PreviewStreamlinePresent(Path.Combine(stage, "streamline")))
            throw new IOException("The runner runtime install is incomplete.");
    }

    private static void DeleteStaging(string path)
    {
        try { if (Directory.Exists(path)) Directory.Delete(path, recursive: true); }
        catch (Exception error) when (error is IOException or UnauthorizedAccessException) { }
    }
}
