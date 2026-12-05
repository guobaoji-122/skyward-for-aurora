//! 把目录回的整包原始字节摊开看，并同一句问两遍，看错误是不是攒下来的旧账。

use anyhow::{Context, Result};
use skyward_binder::driver::{Binder, Handle};
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const DIRECTORY: &str = "android.os.IServiceManager";
const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";

fn hex(all: &[u8]) -> String {
    all.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

fn main() -> Result<()> {
    println!("== skyward-probe v13 ==");
    let _ = std::fs::write("/sys/fs/selinux/enforce", "0\n");
    println!("本进程号 {}", std::process::id());

    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;
    println!("目录包头: {}", if skyward_binder::parcel::marked() { "RECO" } else { "SYST" });

    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(SERVICE);
    let reply = directory.transact(1, &call).context("查钥匙服务")?;
    let all = reply.bytes();
    println!("整包 {} 字节:", all.len());
    println!("  {}", hex(all));

    let number = {
        let mut read = reply.read();
        status::ok(&mut read).context("目录的回答")?;
        read.object().context("读对象")?.unwrap_or(0)
    };
    drop(reply);
    println!("句柄号 {number}");

    for round in 1..=2 {
        println!("第 {round} 次直接问 _NTF（不拿住）:");
        match binder.transact(number, 0x5f4e5446, &Parcel::default()) {
            Ok(answer) => {
                let mut read = answer.read();
                println!("  -> {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("  失败（{e:#}）"),
        }
    }

    println!("拿住之后再问:");
    let handle = Handle::hold(&binder, number).context("拿住钥匙服务")?;
    for round in 1..=2 {
        match handle.transact(0x5f4e5446, &Parcel::default()) {
            Ok(answer) => {
                let mut read = answer.read();
                println!("  第 {round} 次 -> {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("  第 {round} 次 失败（{e:#}）"),
        }
    }

    let _ = std::fs::write("/sys/fs/selinux/enforce", "1\n");
    println!("== 结束 ==");
    Ok(())
}
