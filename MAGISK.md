# 文件搜索、OTG 与 Magisk 模块

本分支不含浏览器：Magisk 页面的「模块仓库」入口已移除，所有功能都在本机完成。

## 文件管理器搜索

文件管理页顶部有搜索框，底栏在未复制/移动文件时显示「浏览 OTG」：

- 只搜索**当前文件夹**，不递归子文件夹。
- 只匹配文件和文件夹的**名称**，不搜索内容。
- 中文名称支持拼音全拼和拼音首字母：`微信` 可以用 `weixin` 或 `wx` 找到。
- 英文和数字按原名匹配，大小写不敏感。
- 搜索结果里点文件夹进入，点文本文件打开编辑器，点其他文件打开文件页。

## OTG

插上 U 盘后，文件管理底栏的「浏览 OTG」直接打开 `/mnt/usb`；没有 U 盘时提示先连接，格式不支持时显示具体原因。

## Magisk / KernelSU / APatch

「高级」→「Magisk 模块」读取：

- `/data/adb/modules`
- `/data/adb/ksu/modules`
- `/data/adb/ap/modules`

会识别 root 方案（`/data/adb/magisk/magisk`、`/data/adb/ksud`、`/data/adb/apd`），
列出模块的 `module.prop` 名称、版本、作者和说明。

- 点模块行切换 `disable` 文件，停用/启用。
- 点「移除」写入 `remove` 标记，由 Magisk 在重启后删除。
- 使用官方 Magisk 时显示已安装版本，可点「检查 GitHub Releases」查看最新版本；
  有新版本时显示「下载并安装更新」，从官方 Releases 下载 APK 并交给安装器。
- 「从本地 zip 安装」打开文件管理器选择 zip，解压到 `/data/adb/modules/<id>`，
  重启后由 Magisk 挂载。
- 需要先解密 data；未解密时页面直接显示「需先解密 data 分区」，而不是「未安装」。
- 没有安装 root 方案时，页面提示先在「安装」中选择官方安装包。

## 限制

- 模块安装**不会执行模块自己的 `customize.sh`/安装脚本**；只适合 overlay 型模块，
  带脚本的模块请用 Magisk 官方安装器。
- root 方案安装包不在 recovery 内自动刷 boot，只在「安装」中按普通安装包处理。
- 未做模块版本比较和自动更新；检查更新只针对 Magisk 本体。
