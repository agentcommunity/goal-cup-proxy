//! The terminal the harness shares with the watchdog (PRD-02 section 8 step 7, PRD-17 P3 to P5),
//! copied from the old `terminal.rs:27-292`.
//!
//! The harness runs in the watchdog's own process group, so every signal the terminal sends that
//! group (Ctrl-C, Ctrl-\, Ctrl-Z, a closed window) reaches the watchdog too. While a [`Shield`] is
//! held those four are caught by a handler that does nothing. Caught, never ignored: a
//! `SIG_IGN` disposition survives `exec`, a caught one is reset to the default. Only `SIGTTOU` is
//! ignored, and only after the harness was forked.

/// The signals a terminal sends its foreground group, which a [`Shield`] catches.
pub const CAUGHT: [libc::c_int; 4] = [libc::SIGINT, libc::SIGQUIT, libc::SIGTSTP, libc::SIGHUP];

/// The handler: it does nothing, so the signal neither ends nor stops the watchdog.
extern "C" fn absorb(_: libc::c_int) {}

/// The terminal's signals caught (and `SIGTTOU` ignored), each restored to what it was before
/// when the shield drops.
#[derive(Debug)]
pub struct Shield {
    saved: Vec<(libc::c_int, libc::sigaction)>,
}

impl Shield {
    /// Catch [`CAUGHT`] and ignore `SIGTTOU`. Take it after the harness was forked. `SA_RESTART`,
    /// so a thread blocked in a read or a write is resumed rather than handed an `EINTR` it was
    /// not written to expect.
    pub fn take() -> std::io::Result<Shield> {
        let mut shield = Shield { saved: Vec::new() };
        let handler = absorb as *const () as libc::sighandler_t;
        for (signal, action) in CAUGHT
            .iter()
            .map(|s| (*s, handler))
            .chain([(libc::SIGTTOU, libc::SIG_IGN)])
        {
            // SAFETY: both structs are zeroed locals, so every field this platform has is a
            // defined value; `sigaction` reads the first and writes the second. The handler
            // does nothing.
            unsafe {
                let mut new: libc::sigaction = std::mem::zeroed();
                new.sa_sigaction = action;
                libc::sigemptyset(&mut new.sa_mask);
                new.sa_flags = libc::SA_RESTART;
                let mut old: libc::sigaction = std::mem::zeroed();
                if libc::sigaction(signal, &new, &mut old) != 0 {
                    // The ones already taken are put back when `shield` drops.
                    return Err(std::io::Error::last_os_error());
                }
                shield.saved.push((signal, old));
            }
        }
        Ok(shield)
    }
}

impl Drop for Shield {
    fn drop(&mut self) {
        restore(&self.saved);
    }
}

fn restore(saved: &[(libc::c_int, libc::sigaction)]) {
    for (signal, old) in saved {
        // SAFETY: `old` is the action `sigaction` itself wrote for this signal.
        unsafe {
            libc::sigaction(*signal, old, std::ptr::null_mut());
        }
    }
}

/// A terminal's modes, as they were when [`Modes::save`] read them.
pub struct Modes {
    fd: libc::c_int,
    saved: libc::termios,
}

impl Modes {
    /// The modes of the terminal on `fd`, or `None` when `fd` is not one.
    pub fn save(fd: libc::c_int) -> Option<Modes> {
        // SAFETY: a zeroed local `tcgetattr` writes on success.
        unsafe {
            let mut saved: libc::termios = std::mem::zeroed();
            (libc::tcgetattr(fd, &mut saved) == 0).then_some(Modes { fd, saved })
        }
    }

    /// Put them back, once the output already written has been sent. A harness killed in raw
    /// mode would otherwise leave the participant's shell typing blind.
    pub fn restore(&self) -> std::io::Result<()> {
        // SAFETY: the struct `tcgetattr` filled, on the descriptor it was read from.
        if unsafe { libc::tcsetattr(self.fd, libc::TCSADRAIN, &self.saved) } == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }
}
