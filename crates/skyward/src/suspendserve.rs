//! The kernel's suspend control, which the weaver's transport asks for a
//! wake lock through before it sends anything to the secure element. The
//! phone's own init serves the control in the installed system, and a
//! recovery runs no init of its own to serve it with: where nobody serves
//! the control, the transport sends nothing, and the weaver's slots stay
//! unknown. So the recovery serves a control of its own. A recovery
//! sleeps never, so the locks it hands out hold nothing back; what the
//! transport asks of the control is answered, and its lock is kept until
//! it is let go.

/// The name the control registers under, which is the one the weaver's
/// transport waits for.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub const SERVICE: &str = "android.system.suspend.ISystemSuspend/default";

#[cfg(target_os = "android")]
mod serving {
    use anyhow::{Context, Result};
    use skyward_binder::driver::Binder;
    use skyward_binder::parcel::{Parcel, Reader};
    use skyward_binder::serve::{Object, Objects};
    use skyward_binder::status::{self, Refusal};
    use std::sync::Arc;

    use super::SERVICE;

    /// The interface the calls of the control are made on, and the one the
    /// wake locks it hands out are asked on.
    const INTERFACE: &str = "android.system.suspend.ISystemSuspend";
    const LOCK: &str = "android.system.suspend.IWakeLock";

    /// The version of both interfaces, and the sum of that version's
    /// definition, which a client asks of what it is given and takes the
    /// word of: the control's own definition is of the recovery's Android,
    /// and the weaver's transport is built against the installed system's,
    /// whose version is the same one.
    const VERSION: i32 = 1;
    const HASH: &str = "";

    /// The methods of the control, by the numbers its interface numbers
    /// them.
    const ACQUIRE_WAKE_LOCK: u32 = 1;
    const IS_SUSPEND_BLOCKED: u32 = 2;
    const MARK_TRY_SUSPEND: u32 = 3;
    const UNMARK_TRY_SUSPEND: u32 = 4;
    const REGISTER_CALLBACK: u32 = 5;
    const UNREGISTER_CALLBACK: u32 = 6;
    const FORCE_SUSPEND: u32 = 7;

    /// The method of a wake lock.
    const RELEASE: u32 = 1;

    /// One wake lock, which the weaver's transport holds while it sends to
    /// the chip. The lock holds nothing back, and its letting go says so.
    struct Lock {
        name: String,
    }

    impl Object<Binder> for Lock {
        fn interface(&self) -> &'static str {
            LOCK
        }

        fn version(&self) -> i32 {
            VERSION
        }

        fn hash(&self) -> &'static str {
            HASH
        }

        fn call(&self, _with: &Binder, code: u32, _read: &mut Reader) -> Result<Option<Parcel>, Refusal> {
            match code {
                RELEASE => {
                    let _ = skyward_sys::kmsg(&format!("suspend: the wake lock of {} is let go", self.name));
                    Ok(Some(status::went_through()))
                }
                _ => Ok(None),
            }
        }

        fn let_go(&self, _with: &Binder) {}
    }

    /// The control itself, which hands out the locks.
    struct Suspend {
        objects: Arc<Objects<Binder>>,
    }

    impl Object<Binder> for Suspend {
        fn interface(&self) -> &'static str {
            INTERFACE
        }

        fn version(&self) -> i32 {
            VERSION
        }

        fn hash(&self) -> &'static str {
            HASH
        }

        fn call(&self, _with: &Binder, code: u32, read: &mut Reader) -> Result<Option<Parcel>, Refusal> {
            match code {
                ACQUIRE_WAKE_LOCK => {
                    let _kind = read.i32().map_err(|e| Refusal::illegal_argument(format!("{e:#}")))?;
                    let name = read.string().map_err(|e| Refusal::illegal_argument(format!("{e:#}")))?;
                    let lock = self.objects.keep(Arc::new(Lock { name: name.clone() }));
                    let _ = skyward_sys::kmsg(&format!("suspend: a wake lock of {name} is held"));
                    let mut reply = status::went_through();
                    reply.object(lock);
                    Ok(Some(reply))
                }
                IS_SUSPEND_BLOCKED | FORCE_SUSPEND => {
                    let mut reply = status::went_through();
                    reply.bool(false);
                    Ok(Some(reply))
                }
                MARK_TRY_SUSPEND | UNMARK_TRY_SUSPEND | REGISTER_CALLBACK | UNREGISTER_CALLBACK => Ok(Some(status::went_through())),
                _ => Ok(None),
            }
        }

        fn let_go(&self, _with: &Binder) {}
    }

    /// How many threads take the calls. A client holds its lock while it
    /// sends to the chip, which the chip's own service takes its time to
    /// answer, so one is never enough.
    const THREADS: usize = 2;

    /// Serve the suspend control for as long as the program runs, and
    /// register it with the service directory.
    pub fn start() -> Result<()> {
        let objects: Arc<Objects<Binder>> = Arc::new(Objects::default());
        let binder = Arc::new(Binder::serving(objects.clone()).context("open the driver to serve the suspend control through")?);
        for thread in 0..THREADS {
            let taking = binder.clone();
            std::thread::Builder::new()
                .name(format!("suspend-{thread}"))
                .spawn(move || {
                    let Err(e) = taking.serve();
                    let _ = skyward_sys::kmsg(&format!("suspend: a thread stopped taking calls: {e:#}"));
                })
                .context("start a thread to take the suspend control's calls")?;
        }
        let service = objects.keep(Arc::new(Suspend { objects: objects.clone() }));
        skyward_binder::service::add(&binder, SERVICE, service)?;
        Ok(())
    }
}

#[cfg(target_os = "android")]
pub use serving::start;
