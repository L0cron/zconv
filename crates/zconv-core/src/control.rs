use std::{
    io,
    process::Child,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone)]
pub struct ConversionControl(Arc<Mutex<State>>);

struct State {
    started: Instant,
    paused_since: Option<Instant>,
    paused_time: Duration,
    stopped: bool,
}

impl Default for ConversionControl {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(State {
            started: Instant::now(),
            paused_since: None,
            paused_time: Duration::ZERO,
            stopped: false,
        })))
    }
}

impl ConversionControl {
    pub fn set_paused(&self, paused: bool) {
        let mut state = self.0.lock().unwrap();
        if state.stopped {
            return;
        }
        if paused {
            if state.paused_since.is_none() {
                state.paused_since = Some(Instant::now());
            }
        } else if let Some(start) = state.paused_since.take() {
            state.paused_time += start.elapsed();
        }
    }

    pub fn stop(&self) {
        self.0.lock().unwrap().stopped = true;
    }
    pub fn is_stopped(&self) -> bool {
        self.0.lock().unwrap().stopped
    }
    pub fn is_paused(&self) -> bool {
        self.0.lock().unwrap().paused_since.is_some()
    }

    /// Elapsed processing time, excluding time paused by the user.
    pub fn active_time(&self) -> Duration {
        let state = self.0.lock().unwrap();
        state.started.elapsed().saturating_sub(
            state.paused_time
                + state
                    .paused_since
                    .map(|start| start.elapsed())
                    .unwrap_or_default(),
        )
    }

    pub fn wait_until_running(&self) -> io::Result<()> {
        loop {
            if self.is_stopped() {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "Conversion stopped",
                ));
            }
            if !self.is_paused() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

#[cfg(unix)]
pub(crate) fn pause_process(child: &Child, paused: bool) -> io::Result<()> {
    // The PID belongs to our unreaped child, so it cannot be reused here.
    let signal = if paused { libc::SIGSTOP } else { libc::SIGCONT };
    if unsafe { libc::kill(child.id() as libc::pid_t, signal) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
pub(crate) fn pause_process(child: &Child, paused: bool) -> io::Result<()> {
    use std::{ffi::c_void, os::windows::io::AsRawHandle};
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSuspendProcess(process: *mut c_void) -> i32;
        fn NtResumeProcess(process: *mut c_void) -> i32;
    }
    let status = unsafe {
        if paused {
            NtSuspendProcess(child.as_raw_handle())
        } else {
            NtResumeProcess(child.as_raw_handle())
        }
    };
    if status >= 0 {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Cannot change process pause state ({status:#x})"
        )))
    }
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn pause_process(_: &Child, _: bool) -> io::Result<()> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "Pause is unavailable on this platform",
    ))
}
