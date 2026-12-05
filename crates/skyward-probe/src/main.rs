//! 在开机后的系统里，把 recovery 对服务目录和钥匙服务发的那几笔调用原样打一遍。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";
const KEYMINT: &str = "android.hardware.security.keymint.IKeyMintDevice";
const KEY: &str = "/metadata/vold/metadata_encryption/key";

fn main() -> Result<()> {
    println!("== skyward-probe v8 ==");
    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;
    println!("目录包头: {}", if skyward_binder::parcel::marked() { "RECO" } else { "SYST" });

    match service::names(&binder) {
        Ok(all) => println!("目录列出 {} 个服务", all.len()),
        Err(e) => println!("目录列不出来（{e:#}）"),
    }

    let handle = match service::find(&binder, SERVICE) {
        Ok(Some(handle)) => {
            println!("find: 找到钥匙服务，pid {}", service::pid(&handle).unwrap_or(0));
            handle
        }
        Ok(None) => {
            println!("find: 没有钥匙服务");
            return Ok(());
        }
        Err(e) => {
            println!("find: 失败（{e:#}）");
            return Ok(());
        }
    };

    let call = Parcel::call_like(KEYMINT, false);
    match handle.transact(1, &call) {
        Ok(reply) => {
            let mut read = reply.read();
            match status::ok(&mut read) {
                Ok(()) => {
                    let version = read.i32().unwrap_or(-1);
                    let level = read.i32().unwrap_or(-1);
                    let name = read.string().unwrap_or_default();
                    println!("getHardwareInfo: version={version} level={level} name={name:?}");
                }
                Err(e) => println!("getHardwareInfo: 被拒（{e:#}）"),
            }
        }
        Err(e) => println!("getHardwareInfo: 发送失败（{e:#}）"),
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

    println!("== 结束 ==");
    Ok(())
}
