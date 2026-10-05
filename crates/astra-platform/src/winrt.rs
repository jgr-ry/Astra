//! Waiting on WinRT operations with a deadline.

use std::time::Duration;

use windows::core::{Error, Result, RuntimeType};
use windows::Win32::Foundation::E_ABORT;
use windows_future::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation};

/// `op.join()`, but for at most `limit`: past it the operation is cancelled
/// and an error returned. `join` alone waits forever, and these calls end in
/// other programs (a media player, an app's logo): one that hangs — a frozen
/// browser — would otherwise stop ASTRA's media or notifications thread for
/// good (no more updates, and its Stop message never read).
///
/// Only "done" crosses threads; the result is read here, as `join` does.
pub(crate) fn join_within<T: RuntimeType + 'static>(op: IAsyncOperation<T>, limit: Duration) -> Result<T> {
    if op.Status()? == AsyncStatus::Started {
        let (tx, rx) = std::sync::mpsc::sync_channel::<()>(1);
        op.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
            let _ = tx.try_send(());
            Ok(())
        }))?;
        if rx.recv_timeout(limit).is_err() {
            let _ = op.Cancel();
            return Err(Error::from(E_ABORT));
        }
    }
    op.GetResults()
}
