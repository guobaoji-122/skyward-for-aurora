//! 问服务目录：你是哪个接口。libbinder 自己在接口检查之前就回答这一问。

use anyhow::{Context, Result};
use skyward_binder::driver::Binder;
use skyward_binder::parcel::Parcel;

fn show(label: &str, bytes: &[u8]) {
    print!("{label}: {} 字节:", bytes.len());
    for x in bytes {
        print!(" {x:02x}");
    }
    println!();
}

fn main() -> Result<()> {
    println!("== skyward-probe v6 ==");
    let binder = Binder::open().context("打开 /dev/binder")?;
    println!("binder: 打开成功");
    let directory = binder.directory()?;

    match directory.transact(0x5f4e5446, &Parcel::default()) {
        Ok(reply) => {
            show("_NTF 原始答复", reply.bytes());
            let mut read = reply.read();
            match read.string() {
                Ok(said) => println!("_NTF 说的是 {said:?}"),
                Err(e) => println!("_NTF 读不出字符串（{e:#}）"),
            }
        }
        Err(e) => println!("_NTF 失败（{e:#}）"),
    }

    match directory.transact(0x5f504944, &Parcel::default()) {
        Ok(reply) => {
            show("_PID 原始答复", reply.bytes());
            let mut read = reply.read();
            match read.i32() {
                Ok(pid) => println!("_PID 说的是 {pid}"),
                Err(e) => println!("_PID 读不出（{e:#}）"),
            }
        }
        Err(e) => println!("_PID 失败（{e:#}）"),
    }

    println!("== 结束 ==");
    Ok(())
}
