using System.Runtime.InteropServices;
using System.Security.Cryptography.X509Certificates;

namespace OmegaLauncher.Web;

/// DLSS neural rendering on the Mods page: the model's file (nvngx_dlssnr.dll), which the
/// player supplies by dropping it on the page or picking it. Nothing downloads or ships it.
/// A file is taken only when its Authenticode signature is valid and NVIDIA Corporation
/// signed it; the runner checks the same again before it loads the file (runner-191,
/// darner_gpu::neural). The path goes to the runner's settings file as DARNER_NEURAL_DLL
/// (OMEGA_NEURAL_DLL here); the strength is F1's NEURAL RENDERING row (OMEGA_NEURAL).
internal sealed partial class Backend
{
    private const string NeuralDllKey = "OMEGA_NEURAL_DLL";
    private const string NeuralFileName = "nvngx_dlssnr.dll";

    private string? neuralMessage;

    /// A dropped or picked file: checked, then saved as the model's file when it passes.
    private object NeuralFile(string path)
    {
        path = path.Trim().Trim('"');
        if (path.Length == 0) return new { ok = false, message = "No file." };
        if (CheckNeuralFile(path) is { } why)
        {
            neuralMessage = why;
            PushState();
            return new { ok = false, message = why };
        }
        Set(NeuralDllKey, Path.GetFullPath(path));
        neuralMessage = null;
        PushState();
        return new { ok = true, message = "Neural rendering model set: signed by NVIDIA Corporation." };
    }

    private object NeuralPick()
    {
        string current = Values().GetValueOrDefault(NeuralDllKey)?.ToString() ?? "";
        using var dialog = new OpenFileDialog
        {
            Title = "Choose NVIDIA's neural rendering model (" + NeuralFileName + ")",
            Filter = "NVIDIA neural rendering model (" + NeuralFileName + ")|" + NeuralFileName + "|DLL files (*.dll)|*.dll",
            CheckFileExists = true,
            InitialDirectory = File.Exists(current) ? Path.GetDirectoryName(current) ?? "" : "",
        };
        if (dialog.ShowDialog(window) != DialogResult.OK) return new { ok = false, changed = false };
        return NeuralFile(dialog.FileName);
    }

    private object NeuralClear()
    {
        Set(NeuralDllKey, "");
        Set("OMEGA_NEURAL", ""); // no file: the toggle goes off with it
        neuralMessage = null;
        PushState();
        return new { ok = true, message = "Neural rendering model removed." };
    }

    /// The Mods card's state: the file in use, whether it still checks out, and a line of text.
    /// Whether the chosen model file checks out (the Mods card's toggle needs it).
    private bool NeuralReady()
    {
        string path = Values().GetValueOrDefault(NeuralDllKey)?.ToString() ?? "";
        return path.Length > 0 && CheckNeuralFile(path) is null;
    }

    private object NeuralState()
    {
        string path = Values().GetValueOrDefault(NeuralDllKey)?.ToString() ?? "";
        string? why = path.Length == 0 ? null : CheckNeuralFile(path);
        return new
        {
            path,
            set = path.Length > 0,
            valid = path.Length > 0 && why is null,
            text = neuralMessage
                ?? (path.Length == 0 ? "No model file. Drop " + NeuralFileName + " here or choose it. It is never downloaded: supply your own copy."
                    : why ?? "Signed by NVIDIA Corporation. Turn it on below, or with F1's NEURAL RENDERING row."),
        };
    }

    /// The last file checked (path, size, write time) and the answer: the check hashes the
    /// whole file (about 260 MB), and the state is sent every second.
    private static (string Path, long Size, DateTime Written, string? Why)? neuralChecked;

    /// Why `path` cannot be the model's file, or null when it can (cached until the file changes).
    private static string? CheckNeuralFile(string path)
    {
        try
        {
            var info = new FileInfo(path);
            if (info.Exists && neuralChecked is { } c && c.Path == path && c.Size == info.Length && c.Written == info.LastWriteTimeUtc)
                return c.Why;
            string? why = CheckNeuralFileNow(path);
            if (info.Exists) neuralChecked = (path, info.Length, info.LastWriteTimeUtc, why);
            return why;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException)
        {
            return "The file could not be checked: " + e.Message;
        }
    }

    private static string? CheckNeuralFileNow(string path)
    {
        try
        {
            if (!File.Exists(path)) return "The file is missing: " + path;
            if (!string.Equals(Path.GetExtension(path), ".dll", StringComparison.OrdinalIgnoreCase)) return "That is not a DLL file.";
            uint code = VerifySignature(path);
            if (code != 0) return $"The file's signature is not valid (0x{code:X8}): use an unmodified copy of NVIDIA's {NeuralFileName}.";
#pragma warning disable SYSLIB0057 // the signer's certificate of a signed file: no replacement API reads it
            using var cert = new X509Certificate2(X509Certificate.CreateFromSignedFile(path));
#pragma warning restore SYSLIB0057
            string signer = cert.GetNameInfo(X509NameType.SimpleName, false);
            if (signer != "NVIDIA Corporation") return $"The file is signed by {signer}, not NVIDIA Corporation.";
            return null;
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException or ArgumentException or System.Security.Cryptography.CryptographicException)
        {
            return "The file could not be checked: " + e.Message;
        }
    }

    // ---- WinVerifyTrust, offline (no revocation check), as the runner does it ----

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    private struct WintrustFileInfo
    {
        public uint cbStruct;
        public string pcwszFilePath;
        public IntPtr hFile;
        public IntPtr pgKnownSubject;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct WintrustData
    {
        public uint cbStruct;
        public IntPtr pPolicyCallbackData;
        public IntPtr pSIPClientData;
        public uint dwUIChoice;
        public uint fdwRevocationChecks;
        public uint dwUnionChoice;
        public IntPtr pFile;
        public uint dwStateAction;
        public IntPtr hWVTStateData;
        public IntPtr pwszURLReference;
        public uint dwProvFlags;
        public uint dwUIContext;
        public IntPtr pSignatureSettings;
    }

    [DllImport("wintrust.dll", ExactSpelling = true, SetLastError = false)]
    private static extern uint WinVerifyTrust(IntPtr hwnd, ref Guid action, ref WintrustData data);

    private static uint VerifySignature(string path)
    {
        var action = new Guid("00AAC56B-CD44-11d0-8CC2-00C04FC295EE"); // WINTRUST_ACTION_GENERIC_VERIFY_V2
        var file = new WintrustFileInfo { cbStruct = (uint)Marshal.SizeOf<WintrustFileInfo>(), pcwszFilePath = path };
        IntPtr filePtr = Marshal.AllocHGlobal(Marshal.SizeOf<WintrustFileInfo>());
        try
        {
            Marshal.StructureToPtr(file, filePtr, false);
            var data = new WintrustData
            {
                cbStruct = (uint)Marshal.SizeOf<WintrustData>(),
                dwUIChoice = 2,          // WTD_UI_NONE
                fdwRevocationChecks = 0, // WTD_REVOKE_NONE
                dwUnionChoice = 1,       // WTD_CHOICE_FILE
                pFile = filePtr,
                dwStateAction = 1,       // WTD_STATEACTION_VERIFY
                dwProvFlags = 0x1000 | 0x10, // WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE
            };
            uint code = WinVerifyTrust(IntPtr.Zero, ref action, ref data);
            data.dwStateAction = 2; // WTD_STATEACTION_CLOSE
            WinVerifyTrust(IntPtr.Zero, ref action, ref data);
            return code;
        }
        finally
        {
            Marshal.DestroyStructure<WintrustFileInfo>(filePtr);
            Marshal.FreeHGlobal(filePtr);
        }
    }
}
