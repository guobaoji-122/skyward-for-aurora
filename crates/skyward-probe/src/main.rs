//! 在系统里把目录的查找方式逐个试一遍，并顺手把 SELinux 临时放宽。

use anyhow::{Context, Result};
use skyward_binder::driver::{Binder, Handle};
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const DIRECTORY: &str = "android.os.IServiceManager";
const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";
const KEYMINT: &str = "android.hardware.security.keymint.IKeyMintDevice";
const KEY: &str = "/metadata/vold/metadata_encryption/key";

fn enforce(value: &str) -> String {
    let now = std::fs::read_to_string("/sys/fs/selinux/enforce").unwrap_or_default().trim().to_string();
    let _ = std::fs::write("/sys/fs/selinux/enforce", value);
    now
}

fn main() -> Result<()> {
    println!("== skyward-probe v11 ==");
    let before = enforce("0\n");
    println!("SELinux 原来是 {before}，已尝试临时放宽");

    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;
    println!("目录包头: {}", if skyward_binder::parcel::marked() { "RECO" } else { "SYST" });
    match service::names(&binder) {
        Ok(all) => println!("目录列出 {} 个服务", all.len()),
        Err(e) => println!("目录列不出来（{e:#}）"),
    }

    let directory = binder.directory()?;
    let mut found: Option<u32> = None;
    for (label, code, flags) in [("lookup", 1u32, false), ("check", 2, false), ("lookup+flags", 1, true), ("check+flags", 2, true)] {
        let mut call = Parcel::call(DIRECTORY);
        call.string(SERVICE);
        if flags {
            call.i32(0);
        }
        match directory.transact(code, &call) {
            Ok(reply) => {
                let mut read = reply.read();
                match status::ok(&mut read) {
                    Ok(()) => match read.object() {
                        Ok(Some(number)) => {
                            println!("{label} 方法号 {code}: 要到了对象 #{number}");
                            found = Some(number);
                            break;
                        }
                        Ok(None) => println!("{label} 方法号 {code}: 空"),
                        Err(e) => println!("{label} 方法号 {code}: 读对象失败（{e:#}）"),
                    },
                    Err(e) => println!("{label} 方法号 {code}: 被拒（{e:#}）"),
                }
            }
            Err(e) => println!("{label} 方法号 {code}: 发送失败（{e:#}）"),
        }
    }

    if let Some(number) = found {
        let handle = Handle::hold(&binder, number).context("拿住钥匙服务")?;

        match handle.transact(0x5f4e5446, &Parcel::default()) {
            Ok(reply) => {
                let mut read = reply.read();
                println!("keymint _NTF: {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("keymint _NTF: 失败（{e:#}）"),
        }

        match handle.transact(0x5f504944, &Parcel::default()) {
            Ok(reply) => {
                let mut read = reply.read();
                println!("keymint _PID: {:?}", read.i32().unwrap_or(-1));
            }
            Err(e) => println!("keymint _PID: 失败（{e:#}）"),
        }

        for marked in [false, true] {
            let label = if marked { "RECO" } else { "SYST" };
            let call = Parcel::call_like(KEYMINT, marked);
            match handle.transact(1, &call) {
                Ok(reply) => {
                    let mut read = reply.read();
                    match status::ok(&mut read) {
                        Ok(()) => {
                            let version = read.i32().unwrap_or(-1);
                            let level = read.i32().unwrap_or(-1);
                            let name = read.string().unwrap_or_default();
                            println!("getHardwareInfo {label}: version={version} level={level} name={name:?}");
                        }
                        Err(e) => println!("getHardwareInfo {label}: 被拒（{e:#}）"),
                    }
                }
                Err(e) => println!("getHardwareInfo {label}: 发送失败（{e:#}）"),
            }
        }

        match std::fs::read(KEY) {
            Ok(bytes) => {
                println!("metadata 的 key: 读到 {} 字节", bytes.len());
                let mut call = Parcel::call_like(KEYMINT, false);
                call.blob(&bytes);
                match handle.transact(13, &call) {
                    Ok(reply) => {
                        let mut read = reply.read();
                        match status::ok(&mut read) {
                            Ok(()) => println!("convertStorageKeyToEphemeral: 成功"),
                            Err(e) => println!("convertStorageKeyToEphemeral: 被拒（{e:#}）"),
                        }
                    }
                    Err(e) => println!("convertStorageKeyToEphemeral: 发送失败（{e:#}）"),
                }
            }
            Err(e) => println!("metadata 的 key: 读不到（{e}）"),
        }
    }

    if let Some(number) = binder.find("android.hardware.gatekeeper.IGatekeeper/default").context("找 gatekeeper")? {
        println!("gatekeeper 句柄: #{number}");
        let handle = Handle::hold(&binder, number).context("拿住 gatekeeper")?;
        match handle.transact(0x5f4e5446, &Parcel::default()) {
            Ok(reply) => {
                let mut read = reply.read();
                println!("gatekeeper _NTF: {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("gatekeeper _NTF: 失败（{e:#}）"),
        }
        match handle.transact(0x5f504944, &Parcel::default()) {
            Ok(reply) => {
                let mut read = reply.read();
                println!("gatekeeper _PID: {:?}", read.i32().unwrap_or(-1));
            }
            Err(e) => println!("gatekeeper _PID: 失败（{e:#}）"),
        }
    } else {
        println!("gatekeeper: 目录里没有");
    }

    enforce("1\n");
    println!("SELinux 已恢复为 1");
    println!("== 结束 ==");
    Ok(())
}
