namespace OmegaLauncher;

/// The installed memory modules, from the firmware's SMBIOS table, for the System check.
internal static class MemoryModules
{
    [System.Runtime.InteropServices.DllImport("kernel32.dll")]
    private static extern uint GetSystemFirmwareTable(uint provider, uint table, byte[]? buffer, uint size);

    /// The firmware's SMBIOS table with Windows' 8-byte header, or empty.
    internal static byte[] SmbiosTable()
    {
        const uint rsmb = 0x52534D42;
        uint size = GetSystemFirmwareTable(rsmb, 0, null, 0);
        if (size < 8 || size > 1 << 20) return [];
        var data = new byte[size];
        return GetSystemFirmwareTable(rsmb, 0, data, size) == size ? data : [];
    }

    /// Whether the firmware lists exactly one fitted memory module, a socketed DDR3, DDR4 or
    /// DDR5 one. Soldered memory can be several channels in one entry, and which channel two
    /// or more modules sit in is named differently by every board, so neither is judged.
    internal static bool Single(byte[] table)
    {
        int fitted = 0;
        bool socketed = false;
        for (int at = 8; at + 4 <= table.Length;)
        {
            int type = table[at], length = table[at + 1];
            if (length < 4 || at + length > table.Length || type == 127) break;
            // Type 17, Memory Device: size 0 is an empty slot.
            if (type == 17 && length > 0x12 && (table[at + 0x0C] | table[at + 0x0D] << 8) != 0)
            {
                fitted++;
                socketed = table[at + 0x0E] is 0x09 or 0x0D && table[at + 0x12] is 0x18 or 0x1A or 0x22;
            }
            // The structure's strings follow it and end with two zero bytes.
            at += length;
            while (at + 1 < table.Length && (table[at] != 0 || table[at + 1] != 0)) at++;
            at += 2;
        }
        return fitted == 1 && socketed;
    }
}
