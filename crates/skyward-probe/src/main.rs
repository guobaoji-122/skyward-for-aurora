//! 把服务目录的每一号都用三种“抬头”各打一遍，看哪一次不是接口名被拒。

use anyhow::{Context, Result};
use skyward_binder::driver::{Binder, Handle};
use skyward_binder::parcel::Parcel;

const DIRECTORY: &str = "android.os.IServiceManager";

fn opened(label: &str) -> Parcel {
    match label {
        "bare" => Parcel::call_bare(DIRECTORY),
        "zero" => {
            let mut p = Parcel::default();
            p.i32(0);
            p.i32(-1);
            p.string(DIRECTORY);
            p
        }
        _ => Parcel::call_like(DIRECTORY, false),
    }
}

fn main() -> Result<()> {
    println!("== skyward-probe v7 ==");
    let binder = Binder::open().context("打开 /dev/binder")?;
    let directory = binder.directory()?;

    for code in 1..=8u32 {
        for label in ["bare", "zero", "min"] {
            let call = opened(label);
            let said = match directory.transact(code, &call) {
                Ok(_) => "通了（没有报错）".to_string(),
                Err(e) => format!("{e:#}"),
            };
            println!("{label} 方法号 {code}: {said}");
        }
    }

    // 再把名字递进去，看有没有哪一号是“参数不对”而不是“接口名不对”。
    for code in 1..=8u32 {
        let mut call = opened("zero");
        call.string("android.hardware.security.keymint.IKeyMintDevice/default");
        let said = match directory.transact(code, &call) {
            Ok(_) => "通了（要到了答复）".to_string(),
            Err(e) => format!("{e:#}"),
        };
        println!("zero+名字 方法号 {code}: {said}");
    }

    let _ = Handle::hold;
    println!("== 结束 ==");
    Ok(())
}
