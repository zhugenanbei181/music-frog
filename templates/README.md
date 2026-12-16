# UI 参考入口

> 层级：L3

- [Shell / NSH](../crates/infiltrator-nsh/README.md)：参考 `src/lib.rs` 的共享界面、`src/main.rs` 的桌面绑定和 `--no-default-features` 的无头测试。移动端复用界面库而不链接桌面宿主。
- [Lumen / Slint](slint/README.md)：`templates/slint` 是工作区内可构建的最小示例，使用记录命令的测试接收器，不启动生产内核。

这两个入口使用本仓库相对路径依赖，不是解压后可独立运行的安装包。
