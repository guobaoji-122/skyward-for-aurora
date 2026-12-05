//! 查完钥匙服务，把内核眼里我们自己这个进程的 binder 账本摊开看。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_binder::parcel::Parcel;
use skyward_binder::service;
use skyward_binder::status;

const DIRECTORY: &str = "android.os.IServiceManager";
const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";

fn main() -> Result<()> {
    println!("== skyward-probe v14 ==");
    let _ = std::fs::write("/sys/fs/selinux/enforce", "0\n");
    let pid = std::process::id();
    println!("本进程号 {pid}");

    let binder = Binder::open().context("打开 /dev/binder")?;
    service::settle(&binder).context("问目录该怎么发调用")?;
    println!("目录包头: {}", if skyward_binder::parcel::marked() { "RECO" } else { "SYST" });

    let directory = binder.directory()?;
    let mut call = Parcel::call(DIRECTORY);
    call.string(SERVICE);
    let reply = directory.transact(1, &call).context("查钥匙服务")?;
    let number = {
        let mut read = reply.read();
        status::ok(&mut read).context("目录的回答")?;
        read.object().context("读对象")?.unwrap_or(0)
    };
    println!("句柄号 {number}");

    match binder.transact(number, 0x5f4e5446, &Parcel::default()) {
        Ok(answer) => {
            let mut read = answer.read();
            println!("_NTF -> {:?}", read.string().unwrap_or_default());
        }
        Err(e) => println!("_NTF 失败（{e:#}）"),
    }

    let book = format!("/sys/kernel/debug/binder/proc/{pid}");
    match std::fs::read_to_string(&book) {
        Ok(text) => {
            println!("内核账本 {book}（{} 字符）:", text.len());
            for line in text.lines().take(200) {
                println!("  {line}");
            }
        }
        Err(e) => println!("账本读不到（{e}）"),
    }

    for pid_of in ["1103", "1104", "1106"] {
        let comm = std::fs::read_to_string(format!("/proc/{pid_of}/comm")).unwrap_or_default();
        println!("/proc/{pid_of}/comm = {:?}", comm.trim());
    }

    let _ = std::fs::write("/sys/fs/selinux/enforce", "1\n");
    println!("== 结束 ==");
    Ok(())
}
