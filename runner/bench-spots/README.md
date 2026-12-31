# Bench spots

The runner build ships this x64 DLL as `bench-spots/omega_spots.asi`. Turn it on in
**Benchmark → My spots**. See [Your own spots](../../bench/README.md#your-own-spots)
for recording and replay.

The C interface follows [Kerosene's add-on header](https://github.com/ACDevkit/Kerosene/blob/main/include/kerosene_addon.h)
(MIT, ABI 1.3). The game calls use the [ViceHook SDK](https://github.com/0x000NULL/vicehook/blob/main/sdk/inc/natives.h)
(MIT) and its GTA VI NativeDB identifiers (CC BY 4.0). Neither mod is bundled.
The add-on shares the test scenes' native bindings and angle detection. It registers
only Kerosene callbacks and never starts a separate ViceHook script.
