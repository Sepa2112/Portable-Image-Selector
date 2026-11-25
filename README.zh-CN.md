# ImageSelector

[English](./README.md) | **中文**

快速**挑图**工具：打开文件夹，用键盘快速保留 / 丢弃 / 打星，再导出选中的图片。适合日常筛选，不用装 Lightroom。

## 功能

- 打开本地任意文件夹（无需导入、无图库）
- 文件列表 + 大图预览
- 电脑端以键盘操作为主
- 保留 / 丢弃 / 1–5 星、撤销、按状态筛选
- 把「保留」导出到源目录下的 `selected` 文件夹
- Windows 免安装 portable 包（解压即用）

不在范围内：RAW 显影、修图、云同步、图库管理。

## 开发环境要求

- Windows 10/11 x64
- [Node.js](https://nodejs.org/)（含 npm）
- [Rust](https://rustup.rs/)（MSVC 工具链）
- WebView2 运行时（Windows 一般自带）

## 开发运行

```powershell
cd app
npm install
npm run tauri dev
```

会启动 Vite 开发服务并打开桌面窗口。

## 打包（免安装）

```powershell
# 在仓库根目录执行
build-portable.bat
```

生成：

- `dist/ImageSelector-portable/ImageSelector.exe` — 解压即用
- `dist/ImageSelector-portable-win64.zip` — 同内容的压缩包

如需安装包，构建后还会出现在 `app/src-tauri/target/release/bundle/`。

## 快捷键（桌面端）

| 按键 | 作用 |
|------|------|
| `←` `→` `↑` `↓` | 上一张 / 下一张 |
| `S` | 保留 |
| `X` | 丢弃 |
| `R` | 重置为未定 |
| `U` | 撤销 |
| `空格` | 缩放切换（适应窗口 ↔ 200%） |
| `F` | 适应窗口 |
| `1`–`5` | 星级 |
| `0` | 清除星级 |
| `Enter` | 导出已保留 |
| `Esc` | 关闭对话框 |

## 项目结构

```text
app/                 Tauri 2 + Vue 3 桌面应用
  src/               Vue 界面
  src-tauri/         Rust 后端（扫描 / 导出）
prototype/           早期 HTML 原型
build-portable.bat   Windows portable 打包脚本
```

## 许可证

[MIT](./LICENSE) © 2026 Sepa2112
