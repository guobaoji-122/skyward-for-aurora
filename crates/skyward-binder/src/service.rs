// The numbering serves the phone's own driver and the host tests.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

#[cfg(target_os = "android")]
use crate::parcel::Parcel;
#[cfg(target_os = "android")]
use crate::status;
use anyhow::{Context, Result};

/// The directory every program registers with and looks things up in.
const DIRECTORY: &str = "android.os.IServiceManager";

/// What the directory numbers the methods it is asked by here. It numbers
/// its methods in the order its interface declares them, and Android 16
/// declared two lookups of its own ahead of the rest; the directory is the
/// recovery's own program, so the version the recovery was built as says
/// which numbering it keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Methods {
    /// Ask for a service, starting one the phone registers lazily.
    get_service: u32,
    /// Ask for a service without waiting for one that has not registered
    /// yet.
    check_service: u32,
    /// Register a service.
    add_service: u32,
    /// List the names registered at the dump priorities given.
    list_services: u32,
    /// Ask whether the phone says it has a service, whether or not it is
    /// running.
    is_declared: u32,
}

/// How the directory of a recovery built as Android version `sdk` numbers
/// its methods.
fn methods_of(_sdk: u32) -> Methods {
    // The recovery's own directory is built from the sources of the version
    // this recovery ships, and that build numbers its methods the older way
    // whatever the installed system is built as: the two lookups Android 16
    // declared come after everything else there, and the calls below reach
    // it at the numbers it keeps to. Reading the system's version into a
    // property only tells the phone's own programs what to expect.
    Methods { get_service: 1, check_service: 2, add_service: 3, list_services: 4, is_declared: 7 }
}

/// The recovery's own version, which its property files give.
const SDK: &str = "ro.build.version.sdk";

/// The version the phone's service directory was told to number its methods
/// by, which is the one the installed system's own programs were built as:
/// the directory answers at that one, and so does everything that calls it.
const DIRECTORY_SDK: &str = "sys.skyward.servicemanager.sdk";

fn methods() -> Result<Methods> {
    let sdk = skyward_sys::prop(DIRECTORY_SDK)
        .or_else(|| skyward_sys::prop(SDK))
        .with_context(|| format!("the recovery says neither {DIRECTORY_SDK} nor {SDK}"))?;
    Ok(methods_of(sdk.parse().with_context(|| format!("the service directory's version is {sdk:?}"))?))
}

/// Every dump priority a service can register at, and the one a service
/// registers at that asks for none.
const DUMP_PRIORITY_ALL: i32 = 0b1111;
const DUMP_PRIORITY_DEFAULT: i32 = 0b1000;

/// Ask any object which process serves it. libbinder answers this itself,
/// for every object, before any interface sees the call.
const DEBUG_PID: u32 = u32::from_be_bytes(*b"_PID");

/// Ask any object which interface it serves, which libbinder answers the
/// same way.
const INTERFACE: u32 = u32::from_be_bytes(*b"_NTF");

/// Ask a service which version of its interface it serves. Every service
/// of the newer kind answers this, numbered from the top of the range its
/// own methods are numbered from the bottom of.
const INTERFACE_VERSION: u32 = 0x00ff_ffff;

/// Which version of `interface` a service serves. It answers this only
/// once it has taken the call as one for that interface, so a service that
/// will not answer it is one that turns the call away before reading
/// anything of what it carries.
#[cfg(target_os = "android")]
pub fn version(service: &crate::driver::Handle, interface: &str) -> Result<i32> {
    let what = format!("ask which version of {interface} is served");
    let reply = service.transact(INTERFACE_VERSION, &Parcel::call(interface)).with_context(|| what.clone())?;
    let mut read = reply.read();
    status::ok(&mut read).with_context(|| what.clone())?;
    read.i32().with_context(|| what)
}

/// Settle how the directory reads a call: the recovery's own copy of
/// libbinder opens a call with a word of its own, and the copy the
/// phone's own partitions were built with reads the interface from where
/// that word sits, turning a marked call away. One question tells which
/// one is answering, and every call after it is written the way it reads.
#[cfg(target_os = "android")]
pub fn settle(binder: &crate::driver::Binder) -> Result<()> {
    if !crate::parcel::marked() {
        return Ok(());
    }
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.i32(DUMP_PRIORITY_ALL);
    let asked = directory
        .transact(methods()?.list_services, &call)
        .and_then(|reply| status::ok(&mut reply.read()));
    if asked.is_err() {
        crate::parcel::set_marked(false);
    }
    Ok(())
}

/// The service registered under `name`, or `None` while nothing has
/// registered it.
#[cfg(target_os = "android")]
pub fn find<'a>(binder: &'a crate::driver::Binder, name: &str) -> Result<Option<crate::driver::Handle<'a>>> {
    let directory = binder.directory()?;
    // A directory that answers at another numbering than the one this
    // recovery calls it by takes the lookup for a method it cannot make,
    // and says so instead of answering nothing. Asking at both the
    // numberings that declare the two lookups always reaches one of them:
    // a lookup answers nothing for a name nothing has registered, so the
    // first answer that comes back is the directory's.
    let numbering = methods()?;
    let mut last = anyhow::anyhow!("the service directory was not asked for {name}");
    // The first lookup starts a service the phone registers lazily, as the
    // key service is; the second only says whether one is registered, and
    // answers nothing for a service that is not running yet.
    for code in [numbering.get_service, numbering.check_service] {
        let mut call = Parcel::call(DIRECTORY);
        call.string(name);
        let reply = match directory.transact(code, &call) {
            Ok(reply) => reply,
            Err(e) => {
                last = e.context(format!("look up {name}"));
                continue;
            }
        };
        let mut read = reply.read();
        let asked = status::ok(&mut read)
            .and_then(|()| read.object())
            .with_context(|| format!("look up {name}"));
        match asked {
            // The driver lets the handle go the moment the answer it came
            // in is given back, so it is taken hold of while the answer is
            // still here. Holding it after the answer went back takes hold
            // of nothing, and every call made through it is refused.
            Ok(Some(number)) => return crate::driver::Handle::hold(binder, number).map(Some),
            Ok(None) => return Ok(None),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// Register the object this program serves under `number`, through
/// `binder`, as the service `name`: for every program to find, none of
/// them in a sandbox, at no dump priority of its own. The directory takes
/// a hardware service only where the phone's description names it.
#[cfg(target_os = "android")]
pub fn add(binder: &crate::driver::Binder, name: &str, number: u64) -> Result<()> {
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(name);
    call.object(number);
    call.bool(false);
    call.i32(DUMP_PRIORITY_DEFAULT);
    let add = methods()?.add_service;
    let mut last = anyhow::anyhow!("the service directory was not asked to register {name}");
    for code in [add, 5] {
        let mut call = Parcel::call(DIRECTORY);
        call.string(name);
        call.object(number);
        call.bool(false);
        call.i32(DUMP_PRIORITY_DEFAULT);
        match directory.transact(code, &call).and_then(|reply| status::ok(&mut reply.read())) {
            Ok(()) => return Ok(()),
            Err(e) => last = e.context(format!("register {name}")),
        }
    }
    Err(last)
}

/// Every name registered with the directory, the directory's own among
/// them.
#[cfg(target_os = "android")]
pub fn names(binder: &crate::driver::Binder) -> Result<Vec<String>> {
    let directory = binder.directory()?;
    // As in find(): the listing is asked for at every numbering it is
    // declared at, and the first that answers with names is the one the
    // directory keeps to.
    let list = methods()?.list_services;
    let mut last = anyhow::anyhow!("the service directory was not asked what has registered");
    for code in [list, 6, 7] {
        let mut call = Parcel::call(DIRECTORY);
        call.i32(DUMP_PRIORITY_ALL);
        let asked = (|| -> Result<Vec<String>> {
            let reply = directory.transact(code, &call).context("list what has registered")?;
            let mut read = reply.read();
            status::ok(&mut read).context("list what has registered")?;
            let count = read.i32().context("read how many have registered")?;
            anyhow::ensure!((0..4096).contains(&count), "the directory says {count} have registered");
            (0..count).map(|_| read.string().context("read a registered name")).collect()
        })();
        match asked {
            Ok(names) => return Ok(names),
            Err(e) => last = e,
        }
    }
    Err(last)
}

/// The process that serves an object.
#[cfg(target_os = "android")]
pub fn pid(service: &crate::driver::Handle) -> Result<u32> {
    let reply = service.transact(DEBUG_PID, &Parcel::default()).context("ask which process serves an object")?;
    let pid = reply.read().i32().context("read which process serves an object")?;
    u32::try_from(pid).with_context(|| format!("an object says process {pid} serves it"))
}

/// The interface an object serves, by its full name.
#[cfg(target_os = "android")]
pub fn interface(service: &crate::driver::Handle) -> Result<String> {
    let reply = service.transact(INTERFACE, &Parcel::default()).context("ask which interface an object serves")?;
    reply.read().string().context("read which interface an object serves")
}

/// Whether the phone's own description says it has this service. The
/// directory turns away a hardware service the description does not name,
/// so a service that will not register is often one the directory cannot
/// see described.
#[cfg(target_os = "android")]
pub fn declared(binder: &crate::driver::Binder, name: &str) -> Result<bool> {
    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(name);
    let declared = methods()?.is_declared;
    let mut last = anyhow::anyhow!("the service directory was not asked whether {name} is described");
    for code in [declared, 9] {
        let mut call = Parcel::call(DIRECTORY);
        call.string(name);
        let asked = (|| -> Result<bool> {
            let reply = directory.transact(code, &call).with_context(|| format!("ask whether {name} is described"))?;
            let mut read = reply.read();
            status::ok(&mut read).with_context(|| format!("ask whether {name} is described"))?;
            read.bool().with_context(|| format!("read whether {name} is described"))
        })();
        match asked {
            Ok(answer) => return Ok(answer),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The positions of getService, checkService, addService, listServices,
    /// registerForNotifications, unregisterForNotifications and isDeclared
    /// in IServiceManager.aidl, and of the two lookups Android 16 put after
    /// the first and the second of them.
    #[test]
    fn the_directory_of_android_16_numbers_its_methods_two_and_four_further_on() {
        assert_eq!(methods_of(33), Methods { check_service: 2, add_service: 3, list_services: 4, is_declared: 7 }, "the 13 Ultra's recovery");
        assert_eq!(methods_of(35), methods_of(33));
        assert_eq!(methods_of(36), methods_of(33), "the directory this recovery ships keeps the older numbering");
        assert_eq!(methods_of(37), methods_of(33));
    }
}
