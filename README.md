# Mark Music Lite

Mark Music Lite 是一款面向个人音乐库的 B 站音乐播放器。打开应用即可进入收藏库，搜索和下载各有独立入口。界面采用 Apple Music 风格的明暗配色和玻璃质感播放栏。

## 音乐库与播放

- 用关键词、BV 号或 B 站链接找歌，再按歌单和收藏整理。
- 扫码登录 B 站后，可以把账号有权访问的收藏夹导入音乐库。
- 调整播放队列、匹配歌曲歌词，或下载歌曲后离线收听。
- 通过「本机资料」导出或导入歌单、收藏、播放记录和设置。
- 诊断记录只保存失败事件，在应用启动、写入或查看记录时清理过期内容。

## 局域网同步

Windows、Android 手机、车机和 Android TV 可以互相发送本机资料。两台设备需连接同一 Wi‑Fi 或手机热点。

1. Windows 和手机从「我的 → 本机资料」进入，车机和电视从「设置 → 本机资料」进入。
2. 接收端打开「接收资料」，发送端打开「发送资料」。
3. 在发送端选中接收设备，两端核对 6 位验证码，由接收方确认。也可在发送端扫描接收端的二维码。
4. 发送完成后，在接收端预览资料，再选择合并或覆盖。

资料通过 HTTPS 在设备之间传输。已下载的音频留在原设备，B 站登录由各设备单独完成。

## 支持的设备

- Windows、macOS、Android 手机和平板、iPhone 和 iPad 使用普通界面。
- Android 车机采用紧凑的横屏布局。Android TV 提供适合远距离观看的封面和遥控器焦点，搜索框支持调用电视的系统语音输入。
- Linux 和 HarmonyOS NEXT 的适配处于测试阶段。

## 本地开发

前端使用 React 和 TypeScript，原生层使用 Tauri 和 Rust，音乐库使用 SQLite。运行桌面应用需要 Node.js 22.12 或更新版本、Rust stable，以及当前系统的 Tauri 构建环境。

```sh
npm ci
npm run tauri dev
```

在浏览器预览界面时，普通版运行 `npm run dev`，车机版运行 `npm run dev:large-screen`。Android 手机、车机与电视的构建命令见 Android 指南。

[开发与打包](docs/DEVELOPMENT.md) · [Android 指南](docs/ANDROID.md) · [诊断说明](docs/DIAGNOSTICS.md) · [更新日志](CHANGELOG.md)

## 许可

项目代码采用 MIT 许可。 [许可证](LICENSE) · [第三方声明](THIRD_PARTY_NOTICES.md)
