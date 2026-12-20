//! Decides whether `codex exec "<prompt>"` should also read stdin as extra context.
//!
//! When a prompt is given as an argument, stdin is optional context. Reading it is only
//! safe when it can reach EOF: a pipe, a regular file, or a socket. Agent harnesses,
//! CI runners and containers often hand the process a non-TTY character device (or a
//! pipe that nobody closes). Blocking on that would leave `codex exec` hanging forever
//! at "Reading additional input from stdin..." without ever starting the turn.

use std::io::Read;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;

const SILENT_STDIN_HINT_DELAY: Duration = Duration::from_secs(5);

/// Returns true when stdin is a source that can carry optional appended context.
#[cfg(unix)]
pub(crate) fn optional_stdin_can_carry_context() -> bool {
    use std::os::fd::AsFd;
    use std::os::unix::fs::FileTypeExt;

    let Ok(fd) = std::io::stdin().as_fd().try_clone_to_owned() else {
        return false;
    };
    let Ok(metadata) = std::fs::File::from(fd).metadata() else {
        return false;
    };
    let file_type = metadata.file_type();
    file_type.is_fifo() || file_type.is_file() || file_type.is_socket()
}

#[cfg(not(unix))]
pub(crate) fn optional_stdin_can_carry_context() -> bool {
    true
}

pub(crate) enum StdinPromptBehavior {
    /// Read stdin only when there is no positional prompt, which is the legacy
    /// `codex exec` behavior for `codex exec` with piped input.
    RequiredIfPiped,
    /// Always treat stdin as the prompt, used for the explicit `codex exec -`
    /// sentinel and similar forced-stdin call sites.
    Forced,
    /// If stdin is piped alongside a positional prompt, treat stdin as
    /// additional context to append rather than as the primary prompt.
    OptionalAppend,
}

/// Reads stdin to EOF. If optional appended stdin stays open without sending EOF,
/// prints a one-time hint explaining how to skip it.
pub(crate) fn read_stdin_to_end(behavior: &StdinPromptBehavior) -> std::io::Result<Vec<u8>> {
    let done = Arc::new(AtomicBool::new(false));
    if matches!(behavior, StdinPromptBehavior::OptionalAppend) {
        let done = Arc::clone(&done);
        std::thread::spawn(move || {
            std::thread::sleep(SILENT_STDIN_HINT_DELAY);
            if !done.load(Ordering::Relaxed) {
                eprintln!(
                    "Still waiting for stdin to close. Run with `< /dev/null` (or close stdin) to start without extra input."
                );
            }
        });
    }
    let mut bytes = Vec::new();
    let result = std::io::stdin().read_to_end(&mut bytes);
    done.store(true, Ordering::Relaxed);
    result.map(|_| bytes)
}
