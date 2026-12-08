# Mark-Music

<p align="center">
  <img src="public/app-icon.png" width="112" height="112" alt="BiliMusic 图标">
</p>

<p align="center">
  基于 BiliMusic Desktop 的 B 站音乐播放器，支持电脑、手机和车机。
</p>

![BiliMusic 桌面端界面](docs/screenshots/bilimusic-desktop.png)

## 下载

[构建与安装说明](docs/DEVELOPMENT.md#打包) · [更新日志](CHANGELOG.md)

| 平台 | 安装包 | 系统与架构 |
| --- | --- | --- |
| macOS | DMG | macOS 12+ · Apple Silicon / Intel |
| Windows | 安装程序 | Windows 10 / 11 · x64 / ARM64 |
| Android 手机 / 平板 | APK | Android 8+ · ARM64 · 系统 WebView 91+ |
| iOS / iPadOS | 自签 IPA | iOS / iPadOS 15+ · ARM64 |
| HarmonyOS NEXT | 未签名 HAP 测试包 | HarmonyOS 6.0+ · ARM64 |
| 车机 / TV | 通用大屏 APK | Android 8+ · ARM64 / ARMv7（32 位）· 系统 WebView 66+ |
| Linux（测试版） | AppImage / DEB | x64 / ARM64 · 尚未经过完整实机测试 |

[iOS 自签安装](docs/iOS-self-sign.md) · [鸿蒙构建与签名](docs/DEVELOPMENT.md#harmonyos-next) · [Android 兼容说明](docs/ANDROID.md)

## 功能

- **整理自己的音乐库**　用关键词、BV 号或 B 站链接搜索视频，按歌单、收藏和文件夹整理。歌单支持自定义排序、批量匹配和查重。
- **带上已有歌单**　导入 B 站收藏夹或已订阅合集，或从网易云、QQ 音乐、酷狗、酷我、咪咕的歌单链接、歌曲列表和 Spotify 导出文件匹配 B 站音源。桌面端支持扫描本地音乐文件夹，按歌曲信息匹配。
- **补全歌曲资料与歌词**　批量匹配封面与歌词，查看逐字歌词、翻译、音译和 B 站字幕。使用 AI 字幕辅助校准歌词偏移。
- **长内容按章节听**　优先显示 B 站原生章节，也可从带时间点的评论导入并编辑章节。合集支持展开分 P、隐藏条目和继续播放。
- **按自己的习惯播放**　拖动队列顺序，切换音质、倍速和随机播放，下载后可离线听。支持响度均衡、断点续播、视频、弹幕和全屏播放。
- **本机资料**　在本机保存歌单、听歌记录和设置，支持导出与导入音乐库备份。
- **适合不同的屏幕**　电脑提供桌面歌词、迷你播放器和自定义快捷键。手机和平板支持后台播放和系统媒体控制。车机 / TV 使用适合触控和遥控器的大屏界面。

## 使用声明

> 仅用于学习和测试，请于下载后24小时内删除。不提供任何破解内容。

Mark-Music 基于 BiliMusic Desktop 开发。 [上游项目](https://github.com/licpp/BiliMusic-Desktop)

- 项目不内置、托管或销售音视频、歌词及封面等媒体资源；相关内容通过第三方服务获取，权利归相应权利人所有。
- 不提供破解服务，不提供绕过会员、付费、地区或其他访问限制的功能。接口可访问不代表取得平台或内容授权。
- 请在适用法律、平台规则与授权允许的范围内使用，未经许可不得复制、传播或用于商业用途。MIT 许可仅适用于本项目代码，不授予第三方内容使用权。

完整内容见[使用声明与隐私说明](DISCLAIMER.md)。请支持原创与正版。

## 开发与贡献

BiliMusic 使用 **React、TypeScript、Rust、Tauri 与 SQLite**。本地开发需要 Node.js 22+、Rust stable，以及目标平台的 Tauri 构建环境。

```sh
npm ci
npm run tauri dev
```

各平台环境、构建和测试步骤见 [开发指南](docs/DEVELOPMENT.md)。

## 开源许可

采用 [MIT License](LICENSE)。第三方代码与依赖见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
