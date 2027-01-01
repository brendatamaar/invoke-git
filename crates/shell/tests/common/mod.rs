//! Shared by the integration tests.

// Some of them only write scripts in their unix tests.
#![cfg_attr(not(unix), allow(dead_code))]

use std::path::Path;

/// Writes an executable script (a hook or a fake git) that can run at once.
///
/// On unix a child process writes it. If this process did, a test on another
/// thread could start a child while the file is open for writing; that child
/// holds the open file until its `exec`, and running the script meanwhile
/// fails with "Text file busy".
pub fn write_script(path: &Path, body: impl AsRef<[u8]>) {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(path)
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        // The pipe is closed at the end of the statement.
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.as_ref())
            .unwrap();
        assert!(child.wait().unwrap().success(), "write {}", path.display());
    }
    #[cfg(not(unix))]
    std::fs::write(path, body).unwrap();
}
