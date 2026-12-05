//! 用同一套查找和调用，去问几个不同的服务：谁是它自己、它的进程号是多少。

use anyhow::{Context, Result};
use skyward_binder::driver::{Binder, Handle};
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const DIRECTORY: &str = "android.os.IServiceManager";

const SERVICES: [&str; 5] = [
    "android.hardware.security.keymint.IKeyMintDevice/default",
    "android.hardware.security.keymint.IKeyMintDevice/strongbox",
    "android.hardware.gatekeeper.IGatekeeper/default",
    "android.hardware.weaver.IWeaver/default",
    "vendor.qti.hardware.qseecom.IQSEECom/default",
];

fn enforce(value: &str) -> String {
    let now = std::fs::read_to_string("/sys/fs/selinux/enforce").unwrap_or_default().trim().to_string();
    let _ = std::fs::write("/sys/fs/selinux/enforce", value);
    now
}

fn look_up(binder: &Binder, wanted: &str) -> Option<u32> {
    let directory = binder.directory().ok()?;
    for (code, flags) in [(1u32, false), (2, false), (1, true), (2, true)] {
        let mut call = Parcel::call(DIRECTORY);
        call.string(wanted);
        if flags {
            call.i32(0);
        }
        if let Ok(reply) = directory.transact(code, &call) {
            let mut read = reply.read();
            if status::ok(&mut read).is_ok() {
                if let Ok(Some(number)) = read.object() {
                    return Some(number);
                }
            }
        }
    }
    None
}

fn ask(binder: &Binder, label: &str, number: u32) {
    let Ok(handle) = Handle::hold(binder, number) else {
        println!("{label}: 句柄 #{number} 拿不住");
        return;
    };
    match handle.transact(0x5f4e5446, &Parcel::default()) {
        Ok(reply) => {
            let mut read = reply.read();
            println!("{label}: _NTF -> {:?}", read.string().unwrap_or_default());
        }
        Err(e) => println!("{label}: _NTF 失败（{e:#}）"),
    }
    match handle.transact(0x5f504944, &Parcel::default()) {
        Ok(reply) => {
            let mut read = reply.read();
            println!("{label}: _PID -> {:?}", read.i32().unwrap_or(-1));
        }
        Err(e) => println!("{label}: _PID 失败（{e:#}）"),
    }
}

fn main() -> Result<()> {
    println!("== skyward-probe v12 ==");
    let before = enforce("0\n");
    let after = std::fs::read_to_string("/sys/fs/selinux/enforce").unwrap_or_default().trim().to_string();
    println!("SELinux 原来是 {before}，现在是 {after}");

    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;
    println!("目录包头: {}", if skyward_binder::parcel::marked() { "RECO" } else { "SYST" });
    match service::names(&binder) {
        Ok(all) => println!("目录列出 {} 个服务", all.len()),
        Err(e) => println!("目录列不出来（{e:#}）"),
    }

    for name in SERVICES {
        match look_up(&binder, name) {
            Some(number) => {
                println!("—— {name} 句柄 #{number}");
                ask(&binder, name, number);
            }
            None => println!("—— {name}: 目录里没有"),
        }
    }

    enforce("1\n");
    println!("SELinux 已恢复为 1");
    println!("== 结束 ==");
    Ok(())
}
