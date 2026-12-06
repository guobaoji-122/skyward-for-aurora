//! The phone's own modules, from its own vendor_boot: the dlkm ramdisk the
//! phone's own system starts its WLAN and its modem with is built by the
//! phone's maker, and the kernel keeps the radio symbols -- which the
//! modules in the partitions' dlkm need -- for the modules it hears from
//! there. So the recovery unpacks that ramdisk and lets the WLAN load its
//! modules from it first.

use anyhow::{bail, Context, Result};
use std::fs;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 22] = b"ANDROID-VENDOR-BOOT!\0\0";
/// The vendor ramdisk that holds the kernel's own modules.
const DLKM: u32 = 3;
/// How many bytes of a table entry the ramdisk's name takes.
const NAME_SIZE: usize = 32;

/// Where the phone's own modules are unpacked to.
pub const STOCK_DIR: &str = "/lib/modules/stock";

/// Unpack the dlkm vendor ramdisk of `partition` into `at`: returns the
/// module files it left there, dependencies beside the drivers that need
/// them, in the order the archive holds them.
pub fn unpack_dlkm(partition: &Path, at: &Path) -> Result<Vec<PathBuf>> {
    let img = fs::File::open(partition).with_context(|| format!("open {}", partition.display()))?;
    let head = read_at(&img, 0, 4096).with_context(|| format!("read the header of {}", partition.display()))?;
    if head[..22] != *MAGIC {
        bail!("{} holds no vendor boot", partition.display());
    }
    let u32_at = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().expect("a header field holds four bytes"));
    let version = u32_at(24);
    if version != 4 {
        bail!("{} is a vendor boot of header version {version}, whose table is not read here", partition.display());
    }
    let page = u32_at(28) as usize;
    if page == 0 || page > 1 << 16 {
        bail!("{} holds an out-of-line page size of {page}", partition.display());
    }
    let ramdisk_size = u32_at(40) as usize;
    let table_size = u32_at(2108) as usize;
    let entry_num = u32_at(2112) as usize;
    let entry_size = u32_at(2116) as usize;
    if entry_size < 12 + NAME_SIZE {
        bail!("{} holds a ramdisk table entry of {entry_size} bytes", partition.display());
    }
    // The table stands past the ramdisk, on a page of its own.
    let table_at = page + ramdisk_size.div_ceil(page) * page;
    let table = read_at(&img, table_at as u64, table_size)
        .with_context(|| format!("read the ramdisk table of {}", partition.display()))?;
    let mut made = Vec::new();
    for e in 0..entry_num {
        let at_e = e * entry_size;
        let size = u32le(&table, at_e) as usize;
        let offset = u32le(&table, at_e + 4) as usize;
        let kind = u32le(&table, at_e + 8);
        let name = String::from_utf8_lossy(&table[at_e + 12..at_e + 12 + NAME_SIZE]);
        let name = name.trim_end_matches('\0');
        // The dlkm ramdisk the phone boots with is one; there is no asking
        // another for the same files.
        if kind != DLKM || size == 0 {
            continue;
        }
        let compressed = read_at(&img, (page + offset * page) as u64, size)
            .with_context(|| format!("read the dlkm ramdisk {name:?} of {}", partition.display()))?;
        let archive = skyward_bootimg::Ramdisk::decode(&compressed)
            .with_context(|| format!("unpack the dlkm ramdisk {name:?} of {}", partition.display()))?;
        for entry in &archive.entries {
            if !entry.name.starts_with("lib/modules/") || entry.is_dir() || entry.data.is_empty() {
                continue;
            }
            let file = Path::new(at).join(entry.name.strip_prefix("lib/modules/").expect("the name is prefixed"));
            if let Some(dir) = file.parent() {
                fs::create_dir_all(dir).with_context(|| format!("make {}", dir.display()))?;
            }
            fs::write(&file, &entry.data).with_context(|| format!("write {}", file.display()))?;
            made.push(file);
        }
        break;
    }
    if made.is_empty() {
        bail!("{} holds no dlkm ramdisk", partition.display());
    }
    Ok(made)
}

fn u32le(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().expect("a table entry holds four bytes"))
}

fn read_at(file: &fs::File, at: u64, len: usize) -> Result<Vec<u8>> {
    let mut buf = vec![0u8; len];
    file.read_exact_at(&mut buf, at).with_context(|| format!("read {len} bytes at {at}"))?;
    Ok(buf)
}

/// The vendor_boot partition of the slot the phone is started on, or the
/// one partition it is, when it has no slots.
pub fn partition(by_name: &Path, suffix: &str) -> PathBuf {
    let name = if suffix.is_empty() { "vendor_boot".to_owned() } else { format!("vendor_boot{suffix}") };
    by_name.join(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_partition_is_named_by_the_slot() {
        assert_eq!(partition(Path::new("/dev/block/by-name"), "_b"), PathBuf::from("/dev/block/by-name/vendor_boot_b"));
        assert_eq!(partition(Path::new("/dev/block/by-name"), ""), PathBuf::from("/dev/block/by-name/vendor_boot"));
    }

    /// A vendor boot the way the phone's own tools pack it: the header on
    /// its page, the dlkm ramdisk on the next, the table past the ramdisk.
    #[test]
    fn unpacks_the_dlkm_ramdisk() -> Result<()> {
        use skyward_bootimg::{lz4_legacy, Entry, Ramdisk};
        const PAGE: usize = 4096;
        let archive = Ramdisk {
            entries: vec![Entry {
                name: "lib/modules/rfkill.ko".into(),
                mode: 0o100644,
                uid: 0,
                gid: 0,
                mtime: 0,
                nlink: 1,
                dev: (0, 0),
                rdev: (0, 0),
                data: b"the module's code".to_vec(),
            }],
        }
        .archive()?;
        let ramdisk = lz4_legacy(&archive);
        let mut table = Vec::new();
        table.extend_from_slice(&u32::try_from(ramdisk.len())?.to_le_bytes());
        table.extend_from_slice(&0u32.to_le_bytes());
        table.extend_from_slice(&DLKM.to_le_bytes());
        let mut name = b"dlkm\0".to_vec();
        name.resize(NAME_SIZE, 0);
        table.extend_from_slice(&name);
        let mut head = vec![0u8; PAGE];
        head[..22].copy_from_slice(MAGIC);
        let mut set = |at: usize, what: u32| head[at..at + 4].copy_from_slice(&what.to_le_bytes());
        set(24, 4);
        set(28, PAGE as u32);
        set(40, ramdisk.len() as u32);
        set(2108, table.len() as u32);
        set(2112, 1);
        set(2116, 44);
        let mut img = head;
        img.extend_from_slice(&ramdisk);
        img.resize(img.len().div_ceil(PAGE) * PAGE, 0);
        img.extend_from_slice(&table);
        let dir = tempfile::tempdir()?;
        let partition = dir.path().join("vendor_boot_b");
        fs::write(&partition, &img)?;
        let made = unpack_dlkm(&partition, &dir.path().join("stock"))?;
        assert_eq!(made, vec![dir.path().join("stock").join("rfkill.ko")]);
        assert_eq!(fs::read(&made[0])?, b"the module's code");
        Ok(())
    }
}
