//! 用修好的查找拿一次钥匙服务，直接把 getHardwareInfo 问到底。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";
const KEYMINT: &str = "android.hardware.security.keymint.IKeyMintDevice";

fn main() -> Result<()> {
    println!("== skyward-probe v16 ==");
    let _ = std::fs::write("/sys/fs/selinux/enforce", "0\n");

    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;

    let handle = service::find(&binder, SERVICE).context("找钥匙服务")?.context("目录里没有钥匙服务")?;
    println!("拿到了钥匙服务，句柄还在");

    match handle.transact(0x5f4e5446, &Parcel::default()) {
        Ok(reply) => {
            let mut read = reply.read();
            println!("_NTF -> {:?}", read.string().unwrap_or_default());
        }
        Err(e) => println!("_NTF 失败（{e:#}）"),
    }
    match handle.transact(0x5f504944, &Parcel::default()) {
        Ok(reply) => {
            let mut read = reply.read();
            println!("_PID -> {:?}", read.i32().unwrap_or(-1));
        }
        Err(e) => println!("_PID 失败（{e:#}）"),
    }

    let call = Parcel::call(KEYMINT);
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
                Err(e) => println!("getHardwareInfo 被拒（{e:#}）"),
            }
        }
        Err(e) => println!("getHardwareInfo 失败（{e:#}）"),
    }

    let _ = std::fs::write("/sys/fs/selinux/enforce", "1\n");
    println!("== 结束 ==");
    Ok(())
}
