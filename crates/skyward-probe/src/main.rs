//! 在开机后的系统里，把 recovery 对服务目录和钥匙服务发的那几笔调用原样打一遍。

use anyhow::{Context, Result};
use skyward_binder::driver::{Binder, Handle};
use skyward_binder::parcel::Parcel;
use skyward_binder::status;

const DIRECTORY: &str = "android.os.IServiceManager";
const SERVICE: &str = "android.hardware.security.keymint.IKeyMintDevice/default";
const KEYMINT: &str = "android.hardware.security.keymint.IKeyMintDevice";
const KEY: &str = "/metadata/vold/metadata_encryption/key";

fn ask_keymint(handle: &Handle, marked: bool) {
    let label = if marked { "reco" } else { "plain" };
    let call = Parcel::call_like(KEYMINT, marked);
    match handle.transact(1, &call) {
        Ok(reply) => {
            let mut read = reply.read();
            match status::ok(&mut read) {
                Ok(()) => println!("  keymint 方法1 {label}: 通了"),
                Err(e) => println!("  keymint 方法1 {label}: 被拒（{e:#}）"),
            }
        }
        Err(e) => println!("  keymint 方法1 {label}: 发送失败（{e:#}）"),
    }
}

fn main() -> Result<()> {
    println!("== skyward-probe v5 ==");
    let binder = Binder::open().context("打开 /dev/binder")?;
    println!("binder: 打开成功");
    let directory = binder.directory()?;

    // 服务目录的方法号在 Android 16 前后挪过位置，抬头的写法也要试，
    // 这里每个号都把三种写法递一遍，看哪一组能把对象要回来。
    let mut found: Option<u32> = None;
    for code in 1..=12u32 {
        for label in ["bare", "plain", "reco"] {
            let mut call = match label {
                "bare" => Parcel::call_bare(DIRECTORY),
                "plain" => Parcel::call_like(DIRECTORY, false),
                _ => Parcel::call_like(DIRECTORY, true),
            };
            call.string(SERVICE);
            let said = match directory.transact(code, &call) {
                Ok(reply) => {
                    let mut read = reply.read();
                    match status::ok(&mut read) {
                        Ok(()) => match read.object() {
                            Ok(Some(number)) => {
                                println!("目录 方法号 {code} {label}: 要到了对象 #{number}");
                                found = Some(number);
                                break;
                            }
                            Ok(None) => "回了空对象".to_string(),
                            Err(e) => format!("读对象失败（{e:#}）"),
                        },
                        Err(e) => format!("被拒（{e:#}）"),
                    }
                }
                Err(e) => format!("发送失败（{e:#}）"),
            };
            println!("目录 方法号 {code} {label}: {said}");
        }
        if found.is_some() {
            break;
        }
    }

    if let Some(number) = found {
        let handle = Handle::hold(&binder, number).context("拿住钥匙服务的对象")?;
        ask_keymint(&handle, false);
        ask_keymint(&handle, true);
    }

    match std::fs::read(KEY) {
        Ok(bytes) => println!("metadata 的 key: 读到 {} 字节", bytes.len()),
        Err(e) => println!("metadata 的 key: 读不到（{e}）"),
    }

    println!("== 结束 ==");
    Ok(())
}
