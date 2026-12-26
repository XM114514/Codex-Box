# Codex Box · Windows 0.5.1 / Android 1.12.0

[项目概述与需求进度](https://github.com/XM114514/Codex-Box/blob/main/md/项目概述.md) · [开发同步规则](https://github.com/XM114514/Codex-Box/blob/main/AGENTS.md) · [GitHub 公开仓库](https://github.com/XM114514/Codex-Box)

供自己的 Windows 电脑和安卓手机在可信局域网内配对。电脑可以接网线，手机可以连 Wi-Fi。无需用户名、API Key 或 ChatGPT 登录。

## 安装前

- [下载 Windows、Android 和 SHA-256 校验清单](https://github.com/XM114514/Codex-Box/releases/tag/v0.5.1)。仓库已公开。旧安卓端如果没配置过更新权限，可直接下载 APK 覆盖同签名旧版。
- 运行 `CodexBox.exe` 需要 Windows 10/11 x64 和 Microsoft Edge WebView2。无需管理员权限。若之前的版本还在托盘，建议先通过它的「退出」菜单关闭，避免同时显示两个托盘入口。
- 手机安装 `CodexBox-1.12.0.apk`，应用名为 Codex Box，包名为 `cn.elaina.codexbox`，版本号 20。请使用这版连接 Windows 0.5.1。
- **请先保护原版数据。** 本机新签名与最初的 1.6.4 不同，Android 无法直接覆盖同包名、不同签名的应用。若需保留原版数据，请先保留原安装并使用原签名密钥重新签包。没有原密钥时，先在旧应用中导出可导出的数据，记录唤醒配置，确认账号可重新登录、可接受其余本地数据丢失后，再卸载原版并安装新版。旧的 `.alpha` 测试包可共存，数据相互独立。本工具不会自动卸载任何应用。[Android 签名说明](https://developer.android.com/studio/publish/app-signing#considerations)
- 1.12.0 的本地签名证书 SHA-256 为 `2ed6bc7d17d9f6c705064e6be32b8044571db1dd7230dd07b73dac6fb0e6d278`。这是 APK 的安装签名。电脑配对使用独立的连接证书，配对成功后会在本机保存连接身份。

## 连接与控制

1. 在电脑打开管理面板，确认「本机网络」选择了正确的物理网卡。手机、电脑要同一子网，避开访客 Wi-Fi 和设备隔离。
2. 在手机进入「遥控 → 连接电脑 → 扫码配对」。第一次扫码时允许使用摄像头，对准电脑二维码。可点击电脑版二维码放大。手机会在本地解析地址、口令和证书指纹，校验后发起连接。二维码包含临时口令，请勿分享或上传。
3. 若不使用相机，可以搜索电脑或手动输入面板完整地址，如 `wss://192.168.1.10:48521`。输入 8 位口令，核对两端四组证书指纹，全部相同后再确认。无需安装系统根证书。
4. 电脑显示「手机已连接」后，手机自动保存电脑返回的有效 IPv4 和 MAC，保留唤醒名称。单独扫码设置的网卡优先。
5. 要查看并操作电脑，先在电脑核对手机 IP，点击「允许电脑控制 → 信任并允许控制」，再进入手机「遥控 → 电脑控制」。如提前进入看到了未授权提示，授权后退出控制页再进入。
6. 支持主屏幕画面、触屏和触控板模式、左右键、拖动、滚轮、文字和快捷键。画面按比例缩放，最高 3840 × 2160、120 帧/秒（设置上限，实际速度取决于设备性能和局域网带宽）。请勿用它处理锁屏、UAC 安全桌面或提权窗口。[Windows 输入权限说明](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)
7. 传输时托盘图标显示红点。手机离开控制页会停止传图，已授予的权限保留。要撤销权限，请点击管理面板「停止并撤销控制」，或右击托盘选择「停止共享并撤销控制」。主连接断开立即停止传输并恢复显示。配对及授权跨进程保留。撤销控制会保留配对，解除配对会让原凭据失效。

## 绑定与设置

- 「遥控」始终显示已绑定电脑。网络断开后在应用前台静默重试。点「取消连接」会暂停自动连接，重开应用仍保留暂停状态。点「连接电脑」即可恢复原绑定。
- 点顶部设备卡查看详情。只有红色「解除配对」并再次确认才会移除设备。两端在线且 PC 为 0.4.0 及以上时可同步撤销。若离线或电脑端版本较旧，需要在电脑设置中另行解绑。已解绑的电脑不会再接受旧凭据。
- PC 顶部齿轮进入设置。登录自启仅针对当前 Windows 用户，在托盘启动。防止休眠仅在程序运行时阻止自动睡眠，允许关屏和主动休眠。允许控制仅对绑定设备生效，开启需要手机在线并在电脑确认，关闭将停止控制。
- 电脑「设置 → 远程开机 → 检测网卡」只读检查所选有线网卡、魔术包、唤醒权限和关机唤醒。基本检查通过且驱动未明确禁用关机唤醒时显示开机码。手机未绑定时在遥控页扫码，已绑定时点顶部卡片再选「扫码配置开机」。开机码仅含 IP 与 MAC，不授予远控权限。主板、固件和断电状态仍影响实际唤醒。
- 首页刷新使用旋转反馈。设置里的「账号管理」暂时沿用添加账号操作。刷新间隔只高亮当前值，浅色、深色和跟随系统之外，Android 12 及以上可选择莫奈取色。选择「玻璃效果 → 液态玻璃」后可调整底栏通透度。开发者模式仍可从关于面板连续轻点五次标题开启。

## 本版使用说明

- 首次从 0.2.0 / 1.7.0 升级，请在新电脑端和手机端重新配对一次。在电脑确认长期信任后，这部手机可操作键鼠、查看画面、锁定和关闭电脑。请只授权自己保管的手机。电脑端使用 Windows DPAPI，手机端使用 Android Keystore。切勿发给他人配对码或密钥。
- 轻触「遥控」顶部卡片查看最近连接的系统、型号、CPU、显卡、内存、屏幕和网络信息，不采集用户名。画面设置可选 360p、720p、1080p、2K（1440p）和 4K（2160p），帧率上限为 30、60、90、120。在「电脑控制 → 操作 → 画面设置」点击应用后重新建立画面通道。画面不放大源屏幕，采用 JPEG，光标随电脑实际指针传输。
- 进入「电脑控制 → 操作 → 隐私模式」。两种模式都需要已授权、正在传输画面且 Windows 仅有一台活动显示器。隐私屏保使用蓝黑背景，在中央显示图标与 CodexBox。遮罩依赖 Windows 10 2004 及更新系统的[窗口捕获排除能力](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)。不会禁止本地键鼠输入，也无法保护安全桌面。请先用无敏感内容的窗口试用。
- 「关闭显示器」会同时加上遮罩，向支持 DDC/CI 的外接屏发送待机指令，保留显卡的桌面输出。显示器是否真正熄屏、显示「无信号」或接受唤醒取决于固件。若不支持，请选「隐私屏保」。使用前先确认显示器已开启 DDC/CI，且能直接操作电源键。
- 在遥控页再次点亮蓝色的当前选项，或在电脑上按 Ctrl + Alt + F11。退出远控、撤销控制、连接中断或超过 6 秒未收到画面续期时，独立守护进程会尝试恢复亮屏。若显示器待机后不再响应，请按实体电源键。锁定电脑需要本机登录解锁，关机请先保存工作。
- 在主页点账号数旁的「重置预测」，按手机时区查看 [RadarUltra 的 Codex 公开预告](https://radarultra.com/zh-hans/codex)、最近重置及近 30 天次数。仅点击时请求公开页面，短暂缓存，不传账号。预告可能延迟，不代表个人额度刷新。页面改版或网络异常时可点「查看来源」。
- 主页按账号单独向 ChatGPT 的 `/backend-api/me` 请求头像。图片不可用时尝试登录资料的其他候选地址。点击头像或首字母可立即重试，并查看访问受限、缺少头像、加载失败等提示。该资料接口可能因账号权限或服务变更而不可用。图片只从允许的 HTTPS 来源获取，不转发账号登录头。隐私模式下显示编号并跳过头像加载。
- 在主页「可用重置」中点击对应条目的「重置」，或用「快捷重置」优先选择最早到期的一次。按指定编号重新查询，若已失效即停止。核对账号和到期时间并确认后才提交一次，结果未知时请先刷新核对。服务不返回条目编号时无法单独兑换。
- 「遥控」已连接且页面可见时约每 3 秒查询一次 Codex 运行状态，包括 Codex.exe 与 OpenAI.Codex 安装包下的 ChatGPT.exe。同名 CLI 也会计入。该状态独立于会话管理，不读取对话或执行任务。
- 「登录账号」与「模型渠道」独立更新。登录信息来自当前 Windows 用户 CODEX_HOME（默认 ~/.codex）下的[登录缓存](https://developers.openai.com/codex/auth)。ChatGPT 登录及第三方模型渠道可以同时存在。隐私模式隐藏邮箱。系统凭据库、工具覆盖登录文件、未同步的运行时状态等可能导致身份无法确认或过时。
- 模型渠道参考当前配置和激活的配置档。默认目录下还会只读核对 CC Switch 的当前选择与 Codex 专用接管开关。仅有 custom 名称时不会推断为第三方。若指向本机网关，按该端口的监听进程区分 CC Switch、Magpie、其他网关和未监听。不会发模型请求，不读取请求记录。CC Switch 选择、网关状态和配置只代表渠道线索，代理内部分流、实际模型调用和扣费归属无法据此确认。配对端仅收到登录分类、可用的邮箱和渠道分类，不传服务地址或密钥。
- 新安装默认 1080p、60 FPS。升级会保留已选的画质与帧率。若之前选了 30 FPS，请在「电脑控制 → 操作 → 画面设置」改成 60 FPS 后点击应用。使用 SIMD JPEG 编码和有界流水线，实际帧率包含采集、网络与手机解码开销。

## 只读对话

1. 升级两端后，在 Windows 设置中开启「允许控制」与「允许读取对话」。读取开关在电脑端程序退出或撤销控制后关闭。打开前确认手机可信，内容可能包含命令、项目路径和私人附件。
2. 在手机「遥控」点击「Codex 对话管理」。可按来源、项目、归档或标题筛选。列表和消息使用分页，打开时加载至最新，本地会话定时追加新消息。点右上角刷新可重新读取已经更新的条目。只提供浏览功能。
3. 本机 Codex 读取当前 Windows 用户 CODEX_HOME 下的 state_5.sqlite、thread_history_1.sqlite 及本地会话日志。普通用户会话跨账号显示。已删除、索引缺失、未落盘或不同格式的记录可能无法读取。支持消息、轮次用时、模型和推理设置、命令输出、差异、搜索、上下文压缩及可用的工具摘要。交互界面显示只读记录，无法复现所有动态组件。
4. Chat 使用手机主页中与电脑当前 ChatGPT 登录邮箱和账号 ID 同时匹配的账号，从 ChatGPT 请求当前分支。电脑仅使用 API 登录时只列本地记录。此接口不保证适用于所有登录权限，若受限会单独提示。手机不会把账号令牌发给电脑，模型渠道不参与账号选择。
5. Markdown、KaTeX 和 Mermaid 随 APK 离线加载。点附件预览本机图片或播放支持的 MP4、WebM 视频，点「保存到手机」下载，期间保持页面打开。Android 10 起使用 Download/CodexBox，更早版本使用应用下载目录。附件按临时编号读取，仅处理可确认的媒体格式。云端附件取决于文件权限及链接可用性。

## 刷新、隐私与声音

- 5 小时和每周满额时隐藏重置时间。刷新间隔可选 1、2、3、10、15、60 或 300 秒。多个账号按顺序请求，遇到限流仍会退避。
- 「遥控 → 电源与隐私 → 隐私模式」下的声音和显示互相独立。激活时会进入电脑控制。声音可单独开关，「关闭显示器」「隐私屏保」互斥。电脑确认后整块按钮亮蓝色，再点选中按钮恢复显示，点另一项直接切换。
- 在「隐私模式」或「电脑控制 → 操作」选「仅控制端播放声音」。电脑用 Windows 进程回环采集系统输出，经加密连接转发 48 kHz 双声道 PCM，静音当前默认播放设备。需要支持进程回环的 Windows（建议 Windows 11）。不采集麦克风。其他独立输出设备、独占模式、受保护音频和临时切换声卡不保证可用。选择「恢复电脑声音」、退出或断线会结束音频回传，原本静音则保持静音。

## 更新与发布

- 两端查询 [GitHub 最新正式版](https://github.com/XM114514/Codex-Box/releases/latest)。PC 使用已登录的 GitHub CLI（gh auth login），启动、重新打开托盘面板及运行中每 30 分钟自动检查（相隔不足一分钟时合并），状态位于左上角版本按钮，点击更新会下载、校验并重启，原程序保留为同目录 .bak。程序应放在可写文件夹内。
- 安卓启动或回到前台时直接读取公开正式版的 SHA256SUMS.txt，无需 GitHub 令牌。旧更新凭据会从本机移除，配对和登录信息保留。发现新版本可更新或暂不更新。勾选「不再提醒」会一直静默到本机应用升级，两个版本号旁仍显示红点。点设置「关于 Codex Box」右侧的版本号或关于页内的版本号可主动更新。下载后校验 SHA-256、包名、签名和递增版本号，系统会要求确认安装。
- 发布前更新两端版本、锁文件、构建路径与说明，提交推送 main 后运行 `./tools/publish.ps1`。脚本在本机从 .work/client.apk 构建签名版，上传到发布草稿并推送版本标签。GitHub Actions 运行 Rust 测试，构建 PC，核对安卓签名和包名，添加 SHA256SUMS.txt 后发布。工作流手动运行普通分支且留空 retry_run 时只构建 PC。签名私钥、原 APK 和令牌不上传。
- 若标签构建成功且发布失败，在草稿和原 Windows 构建产物仍保留时，运行 `gh workflow run release.yml --ref main -f retry_run=<原标签工作流运行编号>`，将尖括号部分替换为数字。工作流会重新核对标签、提交、草稿和 APK。请勿移动版本标签。

## 轻量模式

开启开关后立即收起面板，释放界面子进程。再次打开时仍可管理连接，此时关闭或最小化窗口会释放面板。普通模式下关闭窗口只会隐藏面板。「收起到托盘」在两种模式下都能立即释放界面。单击托盘图标或再次运行 EXE 可恢复面板。

收起面板会保留后台连接，**也会保留已经允许的远程控制**。要结束连接请暂停服务或从托盘退出。偏好保存在 `%LOCALAPPDATA%\CodexBox\mode`。程序仅在用户开启自启时写入当前用户的启动项，不更改防火墙。

## 连接排查

| 现象 | 处理方式 |
| --- | --- |
| 搜索无结果 | 使用面板二维码或完整地址。手机的唤醒设备扫描与电脑配对是两个入口。 |
| 扫码后连不上 | 查看电脑面板的实际端口，默认 48521，被占用时为 48522。连接使用 TCP，搜索使用同端口 UDP。检查所选网卡、设备隔离、VPN 和防火墙，只在可信网络对本应用与本地子网放行。请勿关闭防火墙或向公网映射端口。 |
| 口令过期、证书变化 | 未配对的二维码与口令有效期 5 分钟。刷新口令、重启服务或换网卡会更换证书。连续输错五次会暂停验证 30 秒。 |
| 等待手机重连 | 同时仅允许一部手机。使用配套版本，重开手机应用会用保存的凭据连接。电脑地址变化时尝试寻找唯一的局域网电脑并校验原公钥。只有重装、凭据丢失或主动解绑后才需重新配对。 |
| 控制页没有画面 | 确认使用配套两端版本、主连接在线、电脑已授权且本地屏幕处于可用状态。检查后重新进入控制页。 |

## 开发与验证

可手动运行 Mobile UI smoke，填写公开标签、安卓版本和本地 APK 的 SHA-256。工作流在一次性 Android 14 模拟器中测试冷启动、设置、选中项持久化和关于页，不需要真实账号或连接设备。

- 运行中的 Codex 可用 `cargo test --release --locked live_route_wss -- --ignored --nocapture` 验证配对后的状态字段。该测试仅在回环地址交换数据，只输出身份类型、渠道分类及邮箱是否存在。需要隔离时为测试进程指定临时 CODEX_HOME。

- 在 Android 构建前先运行 npm ci 安装离线渲染依赖。构建后可用 python tools/check_reader.py 测试合成会话，检测到 FFmpeg 时还会验证无声 WebM 播放与跳转。用 tools/check_pairing.py 的 --check-library 选项测试隔离索引和授权。构建 APK 后运行 `python tools/check_binding.py`，测试直接加载本次 APK 的 Java 编译产物，用内存中的偏好、密钥库替身和模拟服务器验证取消、旧回调、重开与恢复。需要下述 org.json 测试依赖。测试不读取手机或真实配对数据。
- 如当前使用已开启唤醒功能的有线网卡，可给 `tools/check_pairing.py` 追加 `--check-wake`，检查 PC 程序的只读检测、状态与二维码显示。此选项不发送唤醒包。

- 运行 `cargo test --release --locked loopback_1080p -- --ignored --nocapture` 进行可复现的 1080p 本机吞吐测试。使用内存测试图和本机 WSS 连接，校验图像尺寸，输出 120 帧的平均帧率和 JPEG 负载速率。测试不访问桌面、手机或真实配对文件。

- 使用 JDK 21 和测试依赖 org.json 20250517 运行离线重置测试。将 jar 放在 .work/deps/json-test.jar 后执行下列命令。测试使用合成响应，不访问真实账号。

```powershell
javac --release 8 -encoding UTF-8 -cp .work/deps/json-test.jar -d .work/reset-test android/ResetCredits.java tools/CheckReset.java android/Radar.java tools/CheckRadar.java android/Portraits.java tools/CheckPortraits.java
java -ea -cp ".work/reset-test;.work/deps/json-test.jar" box.mobile.CheckReset
java -ea -cp ".work/reset-test;.work/deps/json-test.jar" box.mobile.CheckRadar
java -ea -cp ".work/reset-test;.work/deps/json-test.jar" box.mobile.CheckPortraits
```

- 在没有其他 Codex Box 实例运行时，用 `python tools/check_pairing.py release/0.5.1/CodexBox.exe` 验证一次性配对、跨进程重连、长期授权和撤销。测试使用临时配置和模拟手机，只验证远控连接，不请求桌面画面。Codex 运行中可追加 `--check-codex` 验证两次连接和重启后的进程与登录类型，或使用 `--check-login` 在隔离目录中模拟登录方式切换。测试已发布的最新版本时可追加 `--check-update`，用已登录的 GitHub CLI 验证启动检查。
- 电脑端采用 Rust、Tokio、rustls、WebSocket、Win32 原生托盘与 GDI。独立 Tauri 2 子进程托管 React、TypeScript、Tailwind CSS 和 Radix 面板，通过匿名管道接收状态。面板不开放管理端口。仅收到已授权客户端的开始请求后才采集主屏幕，不写入截图文件。
- 安卓使用 `CODEXBOX/2 FIND` 局域网发现，电脑兼容 v1 发现。二维码为 `CBX1|IPv4|端口|8位口令|64位大写证书SHA256`。根路径 WSS 使用 Bearer 口令、initialize 和 initialized。桌面通道 `/box/v1/desktop` 还要求本次主连接签发的临时票据、相同来源地址及本机授权。会话只读和附件分块通过 box/library 传输，box/sound 仅在已授权的视频串流期间可用。
- Windows 构建使用 Rust MSVC、Visual Studio C++ Build Tools、Windows SDK、Node.js 22.12+ 和 npm。在源码目录运行 `.\build.ps1`。输出在 `release\0.5.1`。保留 Cargo.lock 和 package-lock.json。
- 源码包含 PC 源码及基于用户原始 APK 的 Android 扩展与重构建脚本，不含原版完整 Android 工程、原 APK、反编译目录或签名私钥。构建手机端另需 JDK 21、Android SDK 35、build-tools 35.0.0、apktool 2.11.1、Python 3。将 JDK bin 加到 PATH，配置 ANDROID_HOME 和 APKTOOL_JAR。运行 `.\build.ps1 -Apk '原版1.6.4的APK绝对路径'` 生成两端与压缩包。脚本校验输入 APK 和 ZXing 依赖的 SHA-256。 新界面使用 Kotlin 与 Android View，使用 Miuix 的减速和加速曲线。将 KOTLIN_COMPILER_LIB 指向 Gradle 9.2.1 的 lib 目录，默认查找本机 Gradle Wrapper 缓存。构建脚本校验 Miuix 和 AndroidX AAR 的 SHA-256，仅打包所需动效类。
- 构建 APK 后运行 python tools/check_binding.py。可将 tools/CheckMobile.java 编译到临时目录，加入 .work/android/java1120、Android 35 的 android.jar 及 kotlin-stdlib-2.2.20.jar 后，用 java -ea 运行 box.mobile.CheckMobile，覆盖更新提醒、模式切换和动效。
- 今后同签名更新需要妥善保存本机 `.work/android/alpha.jks` 和 `.work/android/local-password`。这是历史构建文件名。请勿随源码或应用分享这两个文件。新工作区首次构建会生成自己的签名。
- `cargo test --release --locked` 使用内存测试图和模拟输入，验证 GDI、JPEG、鉴权、心跳和撤销等。Python 测试需要 Playwright、Edge、psutil 和 websockets。运行 `python tools/check_ui.py` 检查界面。用 JDK 21 编译 `android/Wake.java`、`android/PairCode.java` 与 `tools/CheckQr.java`，以 ZXing 3.5.3 解码 output/playwright 目录中的 qr.png、zoom.png 和 wake.png。关闭同版本实例后运行 `python tools/check_desktop.py release/0.5.1/CodexBox.exe`，以临时配置和本机模拟手机验证窗口、连接、授权和撤销。自动测试不会向正在使用的桌面注入输入，也不能替代手机相机与跨设备实测。
