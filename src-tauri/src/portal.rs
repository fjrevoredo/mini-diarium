//! The part of the XDG desktop portal that Fenmark uses in the Flatpak sandbox.
//!
//! The sandbox lets an app call `org.freedesktop.portal.*`, but not the file manager itself
//! (`org.freedesktop.FileManager1`). So a folder opens through `OpenDirectory` of the OpenURI
//! portal. The call stays on this computer and needs no permission in the Flatpak manifest.
//!
//! API: <https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.OpenURI.html>

use log::warn;
use std::collections::HashMap;
use std::fs::File;
use std::os::fd::AsFd;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{Fd, Value};

const SERVICE: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const OPEN_URI: &str = "org.freedesktop.portal.OpenURI";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// The portal can start on demand, so its first answer can take some seconds.
const ACCEPT_TIMEOUT: Duration = Duration::from_secs(20);
/// The file manager can start slowly, and the portal can ask the user which app to use.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);

/// Opens the folder that contains `item` in the file manager and selects `item`.
///
/// Errors never contain the path.
pub(crate) fn open_directory(item: &Path) -> Result<(), String> {
    // Read-only on purpose: the portal refuses a writable descriptor from a sandboxed app.
    let file = File::open(item).map_err(|e| e.to_string())?;
    ask(file, session_bus, ACCEPT_TIMEOUT, RESPONSE_TIMEOUT)
}

/// The session bus and the name of this app on it.
fn session_bus() -> zbus::Result<(Connection, String)> {
    let bus = Connection::session()?;
    let name = bus.unique_name().map(|n| n.to_string()).unwrap_or_default();
    Ok((bus, name))
}

/// Sends the request on its own thread, because D-Bus calls have no time limit here.
///
/// The thread keeps the connection until the portal responds: the portal can cancel the
/// request of an app that left the bus.
fn ask(
    file: File,
    connect: impl FnOnce() -> zbus::Result<(Connection, String)> + Send + 'static,
    accept_timeout: Duration,
    response_timeout: Duration,
) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("desktop-portal".into())
        .spawn(move || {
            let result = connect()
                .and_then(|(bus, name)| request(&bus, &name, &file, &tx))
                .unwrap_or_else(|e| Err(e.to_string()));
            // The caller can be gone after a timeout.
            let _ = tx.send(result);
        })
        .map_err(|e| e.to_string())?;

    // The first message says that the portal accepted the request, or gives the error.
    rx.recv_timeout(accept_timeout)
        .map_err(|_| "The desktop portal does not answer".to_string())??;
    match rx.recv_timeout(response_timeout) {
        Ok(result) => result,
        Err(RecvTimeoutError::Timeout) => {
            warn!("The desktop portal has not opened the folder yet");
            Ok(())
        }
        Err(RecvTimeoutError::Disconnected) => Err("Background task failed".to_string()),
    }
}

/// Calls `OpenDirectory`, reports on `accepted` that the portal took the request, and waits for
/// the response. The outer error is a D-Bus error, the inner one is a refusal by the portal.
fn request(
    bus: &Connection,
    name: &str,
    file: &File,
    accepted: &Sender<Result<(), String>>,
) -> zbus::Result<Result<(), String>> {
    // One request per connection, so the token does not have to be unique.
    let token = "fenmark";
    // The portal documents this path. Listening before the call cannot miss a fast response.
    let sender = name.trim_start_matches(':').replace('.', "_");
    let handle = format!("{OBJECT}/request/{sender}/{token}");
    let mut responses = Proxy::new(bus, SERVICE, handle, REQUEST)?.receive_signal("Response")?;

    let options = HashMap::from([("handle_token", Value::from(token))]);
    Proxy::new(bus, SERVICE, OBJECT, OPEN_URI)?
        .call_method("OpenDirectory", &("", Fd::from(file.as_fd()), options))?;
    let _ = accepted.send(Ok(()));

    let Some(response) = responses.next() else {
        return Ok(Err("The desktop portal closed the connection".to_string()));
    };
    let (code, _results): (u32, HashMap<String, Value>) = response.body().deserialize()?;
    Ok(match code {
        // 1: the user closed the dialog that asks for an app. That is not an error.
        0 | 1 => Ok(()),
        _ => Err("The desktop portal did not open the folder".to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    use std::sync::{Arc, Mutex};
    use zbus::blocking::connection::Builder;
    use zbus::zvariant::{OwnedFd, OwnedObjectPath, OwnedValue};

    const APP: &str = ":1.42";
    const HANDLE: &str = "/org/freedesktop/portal/desktop/request/1_42/fenmark";
    const LONG: Duration = Duration::from_secs(10);

    /// A portal with the documented signature of `OpenDirectory`. It responds before the call
    /// returns, like a fast portal can do.
    struct FakePortal {
        response: Option<u32>,
        received: Arc<Mutex<Option<String>>>,
    }

    #[zbus::interface(name = "org.freedesktop.portal.OpenURI")]
    impl FakePortal {
        async fn open_directory(
            &self,
            parent_window: String,
            fd: OwnedFd,
            options: HashMap<String, OwnedValue>,
            #[zbus(connection)] bus: &zbus::Connection,
        ) -> OwnedObjectPath {
            assert_eq!(parent_window, "");
            assert_eq!(
                options["handle_token"].downcast_ref::<&str>().unwrap(),
                "fenmark"
            );
            let mut content = String::new();
            File::from(std::os::fd::OwnedFd::from(fd))
                .read_to_string(&mut content)
                .unwrap();
            *self.received.lock().unwrap() = Some(content);
            if let Some(code) = self.response {
                let body = (code, HashMap::<String, OwnedValue>::new());
                bus.emit_signal(None::<&str>, HANDLE, REQUEST, "Response", &body)
                    .await
                    .unwrap();
            }
            OwnedObjectPath::try_from(HANDLE).unwrap()
        }
    }

    /// Runs [`ask`] against a [`FakePortal`] over a direct connection, and returns its result
    /// and the content of the file that the portal received.
    fn ask_fake_portal(response: Option<u32>, wait: Duration) -> (Result<(), String>, String) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("README.md");
        std::fs::write(&path, "selected file").unwrap();
        let received = Arc::new(Mutex::new(None));
        let portal = FakePortal {
            response,
            received: Arc::clone(&received),
        };
        let (app_end, portal_end) = UnixStream::pair().unwrap();
        let server = std::thread::spawn(move || {
            Builder::async_io_unix_stream(portal_end)
                .server(zbus::Guid::generate())
                .unwrap()
                .p2p()
                .serve_at(OBJECT, portal)
                .unwrap()
                .build()
                .unwrap()
        });

        let result = ask(
            File::open(&path).unwrap(),
            || {
                let bus = Builder::async_io_unix_stream(app_end).p2p().build()?;
                Ok((bus, APP.to_string()))
            },
            LONG,
            wait,
        );

        drop(server.join().unwrap());
        let content = received.lock().unwrap().take().unwrap();
        (result, content)
    }

    #[test]
    fn test_portal_receives_the_open_file_and_success_is_ok() {
        let (result, content) = ask_fake_portal(Some(0), LONG);

        assert_eq!(result, Ok(()));
        assert_eq!(content, "selected file");
    }

    #[test]
    fn test_portal_dialog_closed_by_the_user_is_ok() {
        assert_eq!(ask_fake_portal(Some(1), LONG).0, Ok(()));
    }

    #[test]
    fn test_portal_refusal_is_an_error() {
        assert_eq!(
            ask_fake_portal(Some(2), LONG).0.unwrap_err(),
            "The desktop portal did not open the folder"
        );
    }

    #[test]
    fn test_accepted_request_without_a_response_is_ok() {
        assert_eq!(ask_fake_portal(None, Duration::from_millis(50)).0, Ok(()));
    }

    #[test]
    fn test_no_bus_is_an_error() {
        let file = tempfile::tempfile().unwrap();

        let result = ask(file, || Err(zbus::Error::InvalidReply), LONG, LONG);

        assert_eq!(result.unwrap_err(), zbus::Error::InvalidReply.to_string());
    }

    #[test]
    fn test_portal_that_does_not_answer_is_an_error() {
        let (release, wait) = mpsc::channel::<()>();
        let file = tempfile::tempfile().unwrap();

        let result = ask(
            file,
            move || {
                let _ = wait.recv();
                Err(zbus::Error::InvalidReply)
            },
            Duration::from_millis(50),
            LONG,
        );

        drop(release);
        assert_eq!(result.unwrap_err(), "The desktop portal does not answer");
    }

    #[test]
    fn test_missing_item_is_an_error_without_the_path() {
        let error = open_directory(Path::new("/no/such/journal-name")).unwrap_err();

        assert!(!error.contains("journal-name"));
    }
}
