//! 试三遍同样的调用：回包还攥着时问、扔掉回包后问、再问一次。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const DIRECTORY: &str = "android.os.IServiceManager";
const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";

fn main() -> Result<()> {
    println!("== skyward-probe v15 ==");
    let _ = std::fs::write("/sys/fs/selinux/enforce", "0\n");

    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;

    {
        let directory = binder.directory()?;
        let mut call = Parcel::call(DIRECTORY);
        call.string(SERVICE);
        let reply = directory.transact(1, &call).context("查钥匙服务")?;
        let number = {
            let mut read = reply.read();
            status::ok(&mut read).context("目录的回答")?;
            read.object().context("读对象")?.unwrap_or(0)
        };

        println!("甲、回包还攥着时问:");
        match binder.transact(number, 0x5f4e5446, &Parcel::default()) {
            Ok(answer) => {
                let mut read = answer.read();
                println!("  -> {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("  失败（{e:#}）"),
        }

        println!("乙、把回包扔掉之后再问:");
        drop(reply);
        match binder.transact(number, 0x5f4e5446, &Parcel::default()) {
            Ok(answer) => {
                let mut read = answer.read();
                println!("  -> {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("  失败（{e:#}）"),
        }

        println!("丙、再问一次:");
        match binder.transact(number, 0x5f4e5446, &Parcel::default()) {
            Ok(answer) => {
                let mut read = answer.read();
                println!("  -> {:?}", read.string().unwrap_or_default());
            }
            Err(e) => println!("  失败（{e:#}）"),
        }
    }

    let _ = std::fs::write("/sys/fs/selinux/enforce", "1\n");
    println!("== 结束 ==");
    Ok(())
}
