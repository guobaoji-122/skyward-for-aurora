//! 在开机后的系统里，把 recovery 对钥匙服务发的那几笔调用原样打一遍。
//!
//! 目的：不刷机也能看清是哪一步被退回。recovery 里看不到的东西——服务目录
//! 返回的句柄、钥匙服务自己的答复、解密开始那笔调用的返回码——在这里都能打印。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_crypto::keymint::KeyMint;

const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";
const KEY: &str = "/metadata/vold/metadata_encryption/key";

fn main() -> Result<()> {
    println!("== skyward-probe ==");
    let binder = Binder::open().context("打开 /dev/binder")?;
    println!("binder: 打开成功");
    skyward_binder::service::settle(&binder).context("问服务目录该怎么发调用")?;
    println!("服务目录: 包头已定（marked={}）", skyward_binder::parcel::marked());

    match skyward_binder::service::names(&binder) {
        Ok(all) => {
            let key: Vec<&String> = all.iter().filter(|n| n.contains("keymint") || n.contains("gatekeeper") || n.contains("weaver")).collect();
            println!("服务目录: {} 个服务，其中钥匙相关的有 {key:?}", all.len());
        }
        Err(e) => println!("服务目录: 列不出来（{e:#}）"),
    }

    match skyward_binder::service::find(&binder, SERVICE) {
        Ok(Some(handle)) => {
            let pid = skyward_binder::service::pid(&handle).unwrap_or(0);
            println!("find: 找到 {SERVICE}，pid {pid}");
        }
        Ok(None) => println!("find: 没有 {SERVICE}"),
        Err(e) => println!("find: 失败（{e:#}）"),
    }

    let keys = KeyMint::open(&binder).context("打开钥匙服务")?;
    println!("keymint: 打开成功（内部已做过一次自问）");

    match keys.hardware() {
        Ok(h) => println!("getHardwareInfo: 成功 version={} level={} name={:?} author={:?}", h.version, h.security_level, h.name, h.author),
        Err(e) => println!("getHardwareInfo: 失败（{e:#}）"),
    }

    match std::fs::read(KEY) {
        Ok(bytes) => {
            println!("metadata 的 key: 读到 {} 字节", bytes.len());
            match keys.ephemeral_storage_key(&bytes) {
                Ok(wrapped) => println!("convertStorageKeyToEphemeral: 成功，回来 {} 字节", wrapped.len()),
                Err(e) => println!("convertStorageKeyToEphemeral: 失败（{e:#}）"),
            }
        }
        Err(e) => println!("metadata 的 key: 读不到（{e}）"),
    }

    println!("== 结束 ==");
    Ok(())
}
