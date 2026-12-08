//! 1 ms Windows timer resolution while a session plays.
//!
//! By default Windows wakes threads every ~15.6 ms: the AirPlay sender then
//! sends two 8 ms packets at once every 16 ms and the capture is delivered in
//! coarse bursts, which the reduced local buffer cannot absorb (dropouts).
//! Windows 11 also ignores a process's timer request while its windows are
//! hidden, which is AirSend's usual state (notification area), unless the
//! process opts out of that power throttling.

/// Holds the 1 ms timer resolution until dropped.
pub(crate) struct HighResolutionTimer {
    #[cfg(windows)]
    active: bool,
}

#[cfg(windows)]
mod sys {
    use std::ffi::c_void;

    pub const TIMERR_NOERROR: u32 = 0;
    /// `ProcessPowerThrottling` in PROCESS_INFORMATION_CLASS.
    pub const PROCESS_POWER_THROTTLING: i32 = 4;
    pub const PROCESS_POWER_THROTTLING_CURRENT_VERSION: u32 = 1;
    pub const PROCESS_POWER_THROTTLING_EXECUTION_SPEED: u32 = 0x1;
    pub const PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION: u32 = 0x4;

    #[repr(C)]
    pub struct ProcessPowerThrottlingState {
        pub version: u32,
        pub control_mask: u32,
        pub state_mask: u32,
    }

    #[link(name = "winmm")]
    extern "system" {
        pub fn timeBeginPeriod(period: u32) -> u32;
        pub fn timeEndPeriod(period: u32) -> u32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcess() -> *mut c_void;
        pub fn SetProcessInformation(
            process: *mut c_void,
            class: i32,
            information: *const c_void,
            size: u32,
        ) -> i32;
    }
}

impl HighResolutionTimer {
    pub fn acquire() -> Self {
        #[cfg(windows)]
        {
            use sys::*;
            // Control bit set + state bit cleared = "never throttle": keep the
            // timer resolution and full execution speed while hidden.
            let state = ProcessPowerThrottlingState {
                version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                control_mask: PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION
                    | PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                state_mask: 0,
            };
            let throttling_off = unsafe {
                SetProcessInformation(
                    GetCurrentProcess(),
                    PROCESS_POWER_THROTTLING,
                    &state as *const _ as *const std::ffi::c_void,
                    std::mem::size_of::<ProcessPowerThrottlingState>() as u32,
                )
            } != 0;
            let active = unsafe { timeBeginPeriod(1) } == TIMERR_NOERROR;
            tracing::info!(active, throttling_off, "Windows timer resolution set to 1 ms for playback");
            Self { active }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }
}

impl Drop for HighResolutionTimer {
    fn drop(&mut self) {
        #[cfg(windows)]
        if self.active {
            unsafe {
                sys::timeEndPeriod(1);
            }
        }
    }
}
