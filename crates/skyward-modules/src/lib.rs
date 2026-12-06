use anyhow::{anyhow, bail, Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub mod modprobe;
pub mod vendor_boot;

/// Where a module source's files are in the recovery: the vendor_boot
/// ramdisk's modules under /lib/modules, the vendor_dlkm and vendor
/// partitions where they are mounted, and the kernel's own modules in
/// system_dlkm, which it keeps in the folder named for the kernel's own
/// release -- the ones its maker built and signed with the key the kernel
/// carries -- and, for the files that tree is without, in the older
/// `flatten` folder beside them.
pub fn source_dirs(source: &str) -> Result<Vec<PathBuf>> {
    Ok(match source {
        "vendor_boot" => vec![PathBuf::from("/lib/modules")],
        "vendor_dlkm" => vec![PathBuf::from("/vendor_dlkm/lib/modules")],
        "vendor" => vec![PathBuf::from("/vendor/lib/modules")],
        "system_dlkm" => {
            let mut dirs = Vec::new();
            if let Ok(release) = fs::read_to_string("/proc/sys/kernel/osrelease") {
                let release = release.trim();
                if !release.is_empty() {
                    dirs.push(PathBuf::from("/system_dlkm/lib/modules").join(release));
                }
            }
            dirs.push(PathBuf::from("/system_dlkm/flatten/lib/modules"));
            dirs
        }
        _ => bail!("unknown module source {source:?}"),
    })
}

/// Load `names` (module names without `.ko`) with their dependencies. Each
/// comes from the first of `dirs` that holds it, nested or not, and its
/// dependencies from that directory's modules.dep; a module the kernel
/// already has counts as loaded. A module the kernel refuses to take is
/// passed over rather than the whole loading given up -- a kernel that keeps
/// a symbol to itself, as the Qualcomm kernel keeps its radio symbols, has
/// said its word -- and is named in the refusals returned with the files
/// loaded. Returns the files loaded, dependencies first.
pub fn load(dirs: &[PathBuf], names: &[String]) -> Result<(Vec<PathBuf>, Vec<String>)> {
    let mut loaded = Vec::new();
    let mut refused = Vec::new();
    for name in names {
        let file = format!("{name}.ko");
        let dir = dirs
            .iter()
            .find(|d| d.join(&file).is_file() || find_file(d, &file).is_some())
            .ok_or_else(|| anyhow!("the module {name} is in none of the module sources"))?;
        let graph = parse_dep(dir)?;
        for m in graph.load_order(std::slice::from_ref(&file)) {
            let path = graph
                .resolve_path(&m)
                .ok_or_else(|| anyhow!("the module {m} is named in its modules.dep but missing"))?;
            match insmod(&path, "") {
                Ok(()) => loaded.push(path),
                Err(e) if e.downcast_ref::<std::io::Error>().and_then(|io| io.raw_os_error()) == Some(libc::EACCES) => {
                    refused.push(format!("{}: {e}", path.display()))
                }
                Err(e) if e.downcast_ref::<std::io::Error>().and_then(|io| io.raw_os_error()) == Some(libc::ENOENT) => {
                    // The file was found, so ENOENT here is the kernel saying
                    // a symbol the module asks for is one it has not.
                    return Err(anyhow!("the kernel has none of the symbols the module {} needs", path.display()));
                }
                Err(e) => return Err(e).with_context(|| format!("finit_module {}", path.display())),
            }
        }
    }
    Ok((loaded, refused))
}

/// A `modules.dep` graph: each module file mapped to the module files it
/// depends on. Keys and values are reduced to bare file names so the graph is
/// independent of where the modules were sourced from (GKI devices keep them
/// in several places: vendor_boot ramdisk, vendor_dlkm, vendor).
#[derive(Debug, Default)]
pub struct ModuleGraph {
    pub base: PathBuf,
    pub deps: BTreeMap<String, Vec<String>>,
}

pub fn parse_dep(base: impl AsRef<Path>) -> Result<ModuleGraph> {
    let base = base.as_ref().to_path_buf();
    let dep_path = base.join("modules.dep");
    let text = fs::read_to_string(&dep_path)
        .with_context(|| format!("read {}", dep_path.display()))?;
    let mut deps = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((lhs, rhs)) = line.split_once(':') else {
            continue;
        };
        let name = basename(lhs.trim());
        let ds = rhs.split_whitespace().map(basename).collect();
        deps.insert(name, ds);
    }
    Ok(ModuleGraph { base, deps })
}

fn basename(p: &str) -> String {
    Path::new(p)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.to_string())
}

impl ModuleGraph {
    /// Topologically ordered load list. With an empty `requested`, every module
    /// in the graph is scheduled; otherwise only the requested modules and
    /// their transitive dependencies, dependencies first.
    pub fn load_order(&self, requested: &[String]) -> Vec<String> {
        let mut order = Vec::new();
        let mut seen = BTreeSet::new();
        let list: Vec<String> = if requested.is_empty() {
            self.deps.keys().cloned().collect()
        } else {
            requested.to_vec()
        };
        for m in list {
            self.visit(&m, &mut seen, &mut order);
        }
        order
    }

    fn visit(&self, m: &str, seen: &mut BTreeSet<String>, order: &mut Vec<String>) {
        if !seen.insert(m.to_string()) {
            return;
        }
        if let Some(ds) = self.deps.get(m) {
            for d in ds {
                self.visit(d, seen, order);
            }
        }
        order.push(m.to_string());
    }

    pub fn resolve_path(&self, module: &str) -> Option<PathBuf> {
        let direct = self.base.join(module);
        if direct.exists() {
            return Some(direct);
        }
        find_file(&self.base, module)
    }
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().map(|s| s == name).unwrap_or(false) {
            return Some(p);
        }
    }
    None
}

/// Hand the open module `file` to the kernel with the settings `params`.
#[cfg(target_os = "android")]
fn finit_module(file: &fs::File, params: &str) -> std::io::Result<()> {
    use std::os::unix::io::AsRawFd;
    let params = std::ffi::CString::new(params).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let rc = unsafe { libc::syscall(libc::SYS_finit_module, file.as_raw_fd(), params.as_ptr(), 0 as libc::c_int) };
    if rc != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn finit_module(_file: &fs::File, _params: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "modules are loaded only on the phone"))
}

pub fn insmod(path: impl AsRef<Path>, params: &str) -> Result<()> {
    let path = path.as_ref();
    let f = fs::File::open(path).with_context(|| format!("open {}", path.display()))?;
    match finit_module(&f, params) {
        Ok(()) => Ok(()),
        // Already loaded is success for our purposes.
        Err(e) if e.raw_os_error() == Some(libc::EEXIST) => Ok(()),
        Err(e) => Err(e).with_context(|| format!("finit_module {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_dependencies_first() {
        let mut deps = BTreeMap::new();
        deps.insert("a.ko".to_string(), vec!["b.ko".to_string()]);
        deps.insert("b.ko".to_string(), vec!["c.ko".to_string()]);
        deps.insert("c.ko".to_string(), vec![]);
        let g = ModuleGraph { base: PathBuf::new(), deps };
        let order = g.load_order(&["a.ko".to_string()]);
        assert_eq!(order, vec!["c.ko", "b.ko", "a.ko"]);
    }

    #[test]
    fn strips_paths_to_basenames() {
        assert_eq!(basename("kernel/drivers/foo/bar.ko"), "bar.ko");
    }

    #[test]
    fn finds_a_module_nested_in_its_tree() {
        let root = std::env::temp_dir().join(format!("skyward-modules-test-{}", std::process::id()));
        let tree = root.join("kernel/net/rfkill");
        fs::create_dir_all(&tree).unwrap();
        fs::write(tree.join("rfkill.ko"), b"").unwrap();
        let found = find_file(&root, "rfkill.ko");
        fs::remove_dir_all(&root).unwrap();
        assert!(found.is_some(), "a module nested in its tree is found");
    }

    #[test]
    fn system_dlkm_speaks_the_kernel_release_first() {
        let dirs = source_dirs("system_dlkm").unwrap();
        let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        let release = release.trim().to_string();
        if release.is_empty() {
            assert_eq!(dirs, vec![PathBuf::from("/system_dlkm/flatten/lib/modules")]);
        } else {
            assert_eq!(
                dirs,
                vec![PathBuf::from("/system_dlkm/lib/modules").join(&release), PathBuf::from("/system_dlkm/flatten/lib/modules")],
                "the release's own modules are asked before the older flatten folder"
            );
        }
    }

    #[test]
    fn unknown_sources_are_named() {
        assert!(source_dirs("no_such_source").is_err());
    }
}
