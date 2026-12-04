//! The Magisk page's state, and the methods the runtime drives it with.

use super::*;

impl App {
    pub fn set_magisk(&mut self, root: MagiskRoot, modules: Result<Vec<MagiskModule>, String>) {
        let version = self.state.magisk.version.clone();
        let latest = self.state.magisk.latest.clone();
        self.state.magisk = Magisk {
            root,
            modules: Some(modules),
            version,
            latest,
        };
        if self.screen() == Screen::Magisk {
            self.refresh();
        }
    }

    pub fn set_magisk_version(&mut self, version: Option<String>) {
        self.state.magisk.version = version;
        if self.screen() == Screen::Magisk {
            self.refresh();
        }
    }

    pub fn set_magisk_latest(&mut self, latest: Option<String>) {
        self.state.magisk.latest = latest;
        if self.screen() == Screen::Magisk {
            self.refresh();
        }
    }

    /// Install the file of `size` bytes at `path` that was just downloaded,
    /// as a file opened in the file manager installs.
    pub fn install_downloaded(&mut self, path: String, size: u64, now: u64) -> Vec<Effect> {
        self.install_opened(path, size, now)
    }
}
