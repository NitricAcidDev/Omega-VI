//! `OMEGA_DRIVER_WORK` (live switch `driver_work`, on; `0` turns it off): while DLSS generates
//! frames, the driver is told every ten seconds that it has measured enough of the shaders.
//!
//! After pipelines are made, NVIDIA's driver measures how they are used and compiles them again
//! beside the game. The code that puts such a shader in its older form's place writes the cache in
//! which the present on Streamline's pacing thread found an entry without an owner
//! (`nvwgf2umx.dll+0xb1722c` of driver 621.47, five crashes in December 2026). That the driver's
//! own compiler emptied it is likely, not shown. Told this, the driver ends that work, and may
//! measure again in between. It needs no Developer Mode, which switching the work off does
//! (`LARP_D3D12_BG_MODE`, which this leaves alone when set).
//!
//! From mandy (Leonida, <https://github.com/MandyFR/mandy>, GPL-3.0-or-later, `driverwork.rs`),
//! which has it from another port; there a player whose games ended within minutes went on for 46.
//! The thread of its own and the live switch are Omega's.

use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::{
    D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED, D3D12_MEASUREMENTS_ACTION_COMMIT_RESULTS, ID3D12Device6,
};
use windows::core::Interface;

const EVERY: Duration = Duration::from_secs(10);

static TELL: crate::playtest::Trial =
    crate::playtest::Trial::by_hand("driver_work", "OMEGA_DRIVER_WORK", true);

/// Whether the driver is told now: DLSS generates frames, and the switch is on.
fn told_now(generator: Option<crate::dlssfg::Generator>, on: bool) -> bool {
    on && generator == Some(crate::dlssfg::Generator::Dlss)
}

/// Starts the thread that tells the driver, once the title's pipelines are made. The call may
/// wait for the driver, so no thread of the game makes it.
pub(crate) fn begin() {
    if let Err(e) = std::thread::Builder::new().name("larp-driver-work".into()).spawn(run) {
        tracing::warn!("driver's background compiles: no thread to end them from: {e}");
    }
}

fn run() {
    let mut said = false;
    loop {
        std::thread::sleep(EVERY);
        if !told_now(crate::dlssfg::running(), TELL.on()) {
            continue;
        }
        let Some(host) = crate::host::host() else { continue };
        let began = Instant::now();
        let told = host.device.cast::<ID3D12Device6>().and_then(|device| {
            // SAFETY: a live device; no event and no answer asked for.
            unsafe {
                device.SetBackgroundProcessingMode(
                    D3D12_BACKGROUND_PROCESSING_MODE_ALLOWED,
                    D3D12_MEASUREMENTS_ACTION_COMMIT_RESULTS,
                    None,
                    None,
                )
            }
        });
        let ms = began.elapsed().as_millis() as u64;
        match told {
            Ok(()) if !said => tracing::info!(
                ms,
                "driver's background compiles: told every {} s that it has measured enough, while DLSS generates \
                 frames (OMEGA_DRIVER_WORK=0 leaves it alone)",
                EVERY.as_secs()
            ),
            Ok(()) => {}
            Err(e) => {
                tracing::info!("driver's background compiles: they go on, the driver could not be told: {e}");
                return;
            }
        }
        said = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dlssfg::Generator;

    #[test]
    fn the_driver_is_told_only_while_dlss_generates_frames() {
        assert!(told_now(Some(Generator::Dlss), true));
        assert!(!told_now(Some(Generator::Dlss), false));
        assert!(!told_now(Some(Generator::Fsr), true));
        assert!(!told_now(None, true));
    }
}
