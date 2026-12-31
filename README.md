# Mark Music

Mark Music 是一款面向个人音乐库的 B 站音乐播放器，支持歌单、收藏、歌曲歌词和离线下载。界面提供浅色、深色主题和玻璃质感的播放栏。

## 版本

- **标准版**提供推荐歌单、续播入口和最近播放。首页推荐和收藏库歌单支持 Cover Flow 封面浏览。[标准版分支](https://github.com/ayan769/Mark-Music/tree/main)
- **Lite 版**打开即进入收藏库，搜索和下载各有独立入口。Lite 提供 Windows 与 Android 设备之间的局域网资料同步，也提供带遥控器导航和系统语音输入的 Android TV 版。[Lite 版 README](https://github.com/ayan769/Mark-Music/blob/lite/README.md)

## 音乐库与播放

- 用关键词、BV 号或 B 站链接找歌，再按歌单和收藏整理。
- 扫码登录 B 站后，可以把账号有权访问的收藏夹导入音乐库。
- 在播放队列里调整曲目顺序，查看歌词，或下载歌曲后离线收听。
- 歌单、收藏、播放记录和设置保存在本机，可从「本机资料」导入或导出备份。

## 支持的设备

标准版面向 Windows、macOS、Android 手机和平板、iPhone 和 iPad。Android 车机使用独立的大屏界面。Linux 和 HarmonyOS NEXT 的适配处于测试阶段。

## 本地开发

前端使用 React 和 TypeScript，原生层使用 Tauri 和 Rust，音乐库使用 SQLite。运行桌面应用需要 Node.js 22.12 或更新版本、Rust stable，以及当前系统的 Tauri 构建环境。

```sh
npm ci
npm run tauri dev
```

在浏览器预览界面时，标准版运行 `npm run dev`，大屏版运行 `npm run dev:large-screen`。

[开发与打包](docs/DEVELOPMENT.md) · [Android 指南](docs/ANDROID.md) · [更新日志](CHANGELOG.md)

## 许可

项目代码采用 MIT 许可。 [许可证](LICENSE) · [第三方声明](THIRD_PARTY_NOTICES.md)
