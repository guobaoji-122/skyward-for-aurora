//! 在开机后的系统里，把 recovery 对钥匙服务发的那几笔调用原样打一遍。
//!
//! 目的：不刷机也能看清是哪一步被退回。recovery 里看不到的东西——服务目录
//! 返回的句柄、钥匙服务自己的答复、解密开始那笔调用的返回码——在这里都能打印。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_binder::parcel::Parcel;
use skyward_binder::status;
use skyward_crypto::keymint::KeyMint;

const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";
const KEY: &str = "/metadata/vold/metadata_encryption/key";

fn main() -> Result<()> {
    println!("== skyward-probe ==");
    let binder = Binder::open().context("打开 /dev/binder")?;
    println!("binder: 打开成功");
    let directory = binder.directory()?;

    // 最简单的往返：PING 由 libbinder 自己回答，不经过任何接口检查。
    // 它通了就说明传输层没问题，问题在包的抬头。
    match directory.transact(0x5f50_4e47, &Parcel::default()) {
        Ok(reply) => {
            println!("PING: 有答复，{} 字节 {:02x?}", reply.bytes().len(), &reply.bytes()[..reply.bytes().len().min(8)]);
        }
        Err(e) => println!("PING: 失败（{e:#}）"),
    }

    let mut bare = Parcel::call_bare("android.os.IServiceManager");
    print!("bare 抬头: ");
    for x in bare.bytes() {
        print!("{x:02x} ");
    }
    println!();
    bare.i32(0b1111);
    match directory.transact(4, &bare) {
        Ok(reply) => {
            let mut read = reply.read();
            match status::ok(&mut read) {
                Ok(()) => println!("bare 方法号 4: 通了"),
                Err(e) => println!("bare 方法号 4: 被拒（{e:#}）"),
            }
        }
        Err(e) => println!("bare 方法号 4: 发送失败（{e:#}）"),
    }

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
