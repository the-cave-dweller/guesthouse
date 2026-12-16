//! Optional click-to-capture for applications that hide their pointer.
//! The session plugin owns the lease. Only this surface can request a
//! compositor lock, and a manual lock always belongs to the user.
use rustix::fs::OFlags;
use std::fs::OpenOptions;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;

fn leased(run: &Path) -> bool {
    let Ok(file) = OpenOptions::new()
        .read(true)
        .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits() as i32)
        .open(run.join("capture-hidden-cursor.lock"))
    else {
        return false;
    };
    let Ok(info) = file.metadata() else { return false };
    info.is_file()
        && info.uid() == rustix::process::getuid().as_raw()
        && info.mode() & 0o077 == 0
        && info.nlink() == 1
        && matches!(file.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))
}

#[derive(Default)]
pub(super) struct ClickCapture {
    pub automatic: bool,
    released: bool,
}

impl ClickCapture {
    pub fn manual(&mut self) {
        self.automatic = false;
        self.released = true;
    }

    pub fn can_request(&self, run: &Path, hidden: bool, focused: bool) -> bool {
        hidden && focused && !self.released && !self.automatic && leased(run)
    }

    // A manual release must stick through the next click. A new visit to
    // the game (cursor shown or focus lost) arms the option again.
    pub fn release_due(&mut self, run: &Path, hidden: bool, focused: bool) -> bool {
        if !hidden || !focused {
            self.released = false;
        }
        self.automatic && (!hidden || !focused || !leased(run))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_capture_needs_a_live_lease_and_respects_manual_release() {
        let root = std::env::temp_dir().join(format!("capture-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("capture-hidden-cursor.lock");
        let mut click = ClickCapture::default();
        assert!(!click.can_request(&root, true, true));
        let fd = OpenOptions::new().create_new(true).write(true).mode(0o600).open(&path).unwrap();
        fd.try_lock().unwrap();
        assert!(!click.can_request(&root, true, false));
        assert!(!click.can_request(&root, false, true));
        assert!(click.can_request(&root, true, true));
        click.automatic = true;
        assert!(!click.release_due(&root, true, true));
        assert!(click.release_due(&root, false, true));
        assert!(click.release_due(&root, true, false));
        click.manual();
        assert!(!click.can_request(&root, true, true));
        assert!(!click.release_due(&root, false, true));
        assert!(click.can_request(&root, true, true));
        click.automatic = true;
        drop(fd);
        assert!(click.release_due(&root, true, true));
        click.automatic = false;
        assert!(!click.can_request(&root, true, true));
        assert!(!click.release_due(&root, true, true));
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
