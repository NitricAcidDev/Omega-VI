// Names Omega used before its runner no longer carried the upstream project's name, and how a
// file saved under one is read under the other. Players update in place, so every old name
// below still has to work: settings are renamed once in their file, and a folder named the old
// way is renamed on first use (or used where it is when something holds it open).
//
// Plain C# 5 on purpose: scripts/tests/Test-RunnerBuild.ps1 compiles this file in Windows
// PowerShell to test it, with no launcher build.
using System;
using System.Collections.Generic;
using System.IO;

namespace OmegaLauncher
{
    internal static class LegacyNames
    {
        /// Old setting key -> current one, in the OMEGA_ form the pages use. In the settings
        /// file the same keys carry the DARNER_ prefix.
        internal static readonly KeyValuePair<string, string>[] SettingKeys =
        {
            new KeyValuePair<string, string>("OMEGA_VODKA_MNK", "OMEGA_MOUSE_KEYBOARD"),
            new KeyValuePair<string, string>("OMEGA_ENV_VODKA_SCOPED_BARRIERS", "OMEGA_ENV_OMEGA_SCOPED_BARRIERS"),
            new KeyValuePair<string, string>("OMEGA_ENV_VODKA_BATCH_DETILE", "OMEGA_ENV_OMEGA_BATCH_DETILE"),
        };

        /// Names of folders, files and processes of earlier installs, still looked for.
        internal const string OldStorageFolder = "vodka";
        internal const string OldExeName = "Omega Vodka Preview.exe";
        internal const string OldProcessName = "vodka";
        /// Environment variables with this prefix are still passed to the runner.
        internal const string OldEnvironmentPrefix = "VODKA_";

        /// The shader cache folder inside a cache folder the player chose.
        internal const string CacheFolderName = "omega-runner-cache";
        internal const string OldCacheFolderName = "omega-vodka-cache";

        /// The current name of a setting key (OMEGA_ form), or the key itself.
        internal static string CurrentKey(string key)
        {
            foreach (KeyValuePair<string, string> pair in SettingKeys)
                if (string.Equals(pair.Key, key, StringComparison.Ordinal)) return pair.Value;
            return key;
        }

        /// Renames old keys in settings file lines. A key already present under its new name
        /// wins and the old line is dropped, so the old value cannot come back later when the
        /// new one is reset. True when any line changed.
        internal static bool RenameSettingLines(IList<string> lines, string prefix)
        {
            bool changed = false;
            foreach (KeyValuePair<string, string> pair in SettingKeys)
            {
                string oldKey = prefix + pair.Key.Substring("OMEGA_".Length);
                string newKey = prefix + pair.Value.Substring("OMEGA_".Length);
                bool newExists = false;
                for (int i = 0; i < lines.Count; i++)
                    if (KeyOf(lines[i]) == newKey) newExists = true;
                for (int i = lines.Count - 1; i >= 0; i--)
                {
                    if (KeyOf(lines[i]) != oldKey) continue;
                    changed = true;
                    if (newExists) { lines.RemoveAt(i); continue; }
                    int split = lines[i].IndexOf('=');
                    lines[i] = newKey + lines[i].Substring(split);
                    newExists = true;
                }
            }
            return changed;
        }

        private static string KeyOf(string line)
        {
            int split = line.IndexOf('=');
            if (split <= 0) return "";
            string name = line.Substring(0, split).Trim();
            return name.StartsWith("#", StringComparison.Ordinal) ? "" : name;
        }

        /// The shader cache folder inside a folder the player chose. A cache saved under the old
        /// name is the hours of shader work, so it is renamed, not started again; when it cannot
        /// be renamed it keeps being used where it is.
        internal static string CacheDirectory(string chosenFolder)
        {
            string current = Path.Combine(chosenFolder, CacheFolderName);
            string old = Path.Combine(chosenFolder, OldCacheFolderName);
            if (Directory.Exists(current) || !Directory.Exists(old)) return current;
            try
            {
                Directory.Move(old, current);
                return current;
            }
            catch (IOException) { return old; }
            catch (UnauthorizedAccessException) { return old; }
        }
    }
}
