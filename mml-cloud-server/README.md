# M²L 存档云同步服务器

独立 HTTP 服务，使用 ColorMC 的 SHA1 文件清单、差异 ZIP 与
`cloud_delete.json` 删除清单。启动器提供手动同步：先同步实例配置与模组，再同步存档；
每份存档有一份云端完整镜像，另可追加多份完整备份。

服务端可以生成连接链接，把地址与两把密钥打包成一段文本，粘贴进启动器即可填写连接参数。

## 运行

将 `cloud-server.example.json` 复制为自己的 `cloud-server.json`，替换两种密钥。
示例中的占位符不能用于实际部署。每个密钥至少 16 个字符，建议使用独立随机密钥。
`Clients` 的值是每个客户端账户的配额，单位字节。示例为 1 GiB。
`PublicUrl` 是生成链接用的对外地址，例如 `https://cloud.example.com`；
留空时按 `Listen` 生成，监听 `0.0.0.0` 时换成 `127.0.0.1`，只适合本机测试。

在仓库根运行：

```sh
cargo run -p mml-cloud-server -- serve --config mml-cloud-server/cloud-server.json
```

也可构建独立可执行文件：

```sh
cargo build -p mml-cloud-server --release
./target/release/mml-cloud-server serve --config /path/to/cloud-server.json
```

Windows 可执行文件为 `target/release/mml-cloud-server.exe`。
不带子命令时，唯一位置参数为配置文件；未传入时读取当前工作目录下的 `cloud-server.json`。
JSON 使用无 BOM 的 UTF-8；相对 `DataDir` 以配置文件所在目录为基准。
配置在启动时读取，改密钥和配额后重启生效。Ctrl+C 正常退出。

### 一键启动脚本

Windows：

```powershell
.\mml-cloud-server\start.ps1
```

Linux / macOS：

```bash
bash mml-cloud-server/start.sh
```

首次运行会在脚本同目录生成 `cloud-server.json`，随机生成服务器密钥与一个客户端密钥，
打印连接链接后直接启动服务。配置已存在时不会覆盖；监听地址、配额与对外地址可用脚本参数或
环境变量覆盖，见脚本头部说明。

服务启动后，**当前控制台可以直接输入管理命令**，不用另开窗口：

```text
> help
> account list
> account add            # 依次提示输入名称与配额
> space
> stop
```

`account add` 在控制台里会先问名称，再问配额（直接回车用默认 1G）；也可以一行写完：

```text
> account add --name 同学 --quota 2G
```

添加成功后会把**可直接粘贴的链接**单独打印一行。之后想再取这个链接：

```text
> account link 同学
mmlcloud://connect?d=...
```

也可以直接 `link 同学`；`link` 与 `account link` 都接受账户名称或客户端密钥。账户与配额的改动会立即写回配置并热加载，
不需要重启；输入 `stop`（`quit` / `exit` 同义）或按 Ctrl+C 停止服务。

默认只监听本机。跨电脑使用时，在前面配置 HTTPS 反向代理，并将启动器连接地址设为
该 HTTPS 地址。代理须转发 POST、鉴权头和请求体，允许至少 256 MiB 的请求体以及
最长 300 秒的请求。不要把 `DataDir` 配成静态网站目录。

### 账户与空间管理

```sh
# 列出账户、配额与已用空间
cargo run -p mml-cloud-server -- account list --config mml-cloud-server/cloud-server.json

# 新增账户，默认自动生成密钥；也可以用 --key 指定
cargo run -p mml-cloud-server -- account add --config mml-cloud-server/cloud-server.json --name 同学 --quota 2G

# 修改配额，SIZE 支持 512M / 1G / 1048576
cargo run -p mml-cloud-server -- account quota --config mml-cloud-server/cloud-server.json --key mml_xxx --quota 512M

# 移除授权，云端数据保留
cargo run -p mml-cloud-server -- account remove --config mml-cloud-server/cloud-server.json --key mml_xxx

# 连云端数据一起删除
cargo run -p mml-cloud-server -- account remove --config mml-cloud-server/cloud-server.json --key mml_xxx --purge

# 所有账户的空间汇总
cargo run -p mml-cloud-server -- space --config mml-cloud-server/cloud-server.json

# 按账户名称或密钥取连接链接
cargo run -p mml-cloud-server -- account link --config mml-cloud-server/cloud-server.json 同学

# 单独生成密钥，不写配置
cargo run -p mml-cloud-server -- key --count 2
```

`--config` 省略时读取当前目录的 `cloud-server.json`。`account add` 会打印新账户的密钥和
可直接粘贴的连接链接；`account list` 与 `space` 的“已用”按该账户在 `DataDir` 下的实际占用计算，
名称存在配置的 `Names` 里，没填名称的账户显示为 `-`。

管理命令直接改配置文件，**运行中的服务不会热加载**，改完请重启；`--purge` 会删除数据，
最好在服务停止时执行。写回配置使用无 BOM 的 UTF-8 与临时文件替换。

### 生成连接链接

配置就绪后运行：

```sh
cargo run -p mml-cloud-server -- link --config mml-cloud-server/cloud-server.json
```

会为 `Clients` 里的每个客户端密钥打印一条 `mmlcloud://connect?d=...`；
只想给某一个密钥生成时加 `--client <密钥>`。链接里含两把密钥，按密码对待，
不要发到公开频道。启动器的「资源管理 → 存档 → 存档云同步」里粘贴即可填入服务器、
服务器密钥与客户端密钥；核心程序本身不解析 `mmlcloud://` 协议，只接受粘贴。

每个客户端密钥对应一个独立账户。多台电脑使用相同客户端密钥即可访问同一份数据，
不同密钥彼此隔离；`ServerKey` 是服务器共享凭据。配置文件包含密钥，应限制其读取权限。
同一数据目录只允许一个服务进程；备份整个目录前请停止服务。

## 启动器入口

1. 打开实例的“资源管理 → 存档 → 存档云同步”。
2. 粘贴服务器生成的连接链接，或手工填写服务器地址、服务器密钥和客户端密钥，保存并连接。
3. 多台电脑将“云端实例 UUID”设为相同值，或在一台电脑上点“复制实例链接”再到另一台粘贴，
   然后启用同步。
4. 先同步实例配置：上传或拉取 `.minecraft/config`、`mods`、`options.txt` 等内容。
5. 退出目标游戏后，对具体存档选择上传或下载；勾选“同步存档前先同步实例配置”时，
   第 4 步会在每次存档同步前自动执行。

上传使云端匹配本地，下载使本地匹配云端，源端没有的文件也会从目标移除。
操作前会显示确认；暂停同步会保留云端数据。上传使用修订号拒绝并发覆盖。
同步期间启动器阻止该实例启动，并阻止同一实例再次同步。
每次操作使用当前对话框显示的连接参数，其它窗口保存配置不会改变这次操作的目的地。

每份存档的云端完整镜像在 `worlds/<存档名 SHA1>/files`；额外备份在
`backups/<存档名 SHA1>/<备份 id>/`，每份都是完整快照，含 `backup.json` 的上传时间、
备注与文件清单。备份占用同一份配额，上传前会先检查空间。

下载替换前，将本地旧存档保留在实例备份目录的 `cloud/<存档目录>/<备份 UUID>/`；
实例配置被覆盖或删除的文件保留在 `cloud/instance/<备份 UUID>/`。
对话框中的“打开下载前备份”可打开其父目录。需要恢复时，先退出游戏，保留当前目录，
再把所选备份目录复制回该实例 `saves/` 下的原存档名。

单次压缩包最多 256 MiB、一个快照展开后最多 1 GiB、最多 100,000 个文件。
`session.lock` 不参与同步。路径穿越、软链接、Windows 保留名和包内大小写重复会被拒绝。
服务在隔离副本应用更新并检查配额，提交标记支持重启后恢复被中断的替换；
这不等于文件系统断电持久性保证，仍需保留独立备份。

## 协议与验证

支持的 ColorMC POST 端点：

```text
/check /getstate /getlist
/haveuuid /startuuid /stopuuid
/getconfiginfo /getconfigfiles /putconfig /pullconfig
/getworldlist /getworldfiles /putworld /pullworld /deleteworld
/getworldbackups /putworldbackup /pullworldbackup /deleteworldbackup
```

鉴权放在 `serverkey` / `clientkey` 请求头；实例为 `uuid`，存档为 URL 编码的 `name`，
备份为 `backup` 头里的备份 id，备份备注用 `note` 头传 URL 编码文本。
成功 JSON 返回 `res:100`；停用 101、缺失 102、无变化 103、限额 104、
修订冲突 105、鉴权失败 300。下载成功返回 ZIP，无变化为 HTTP 400 + JSON，
保持 ColorMC 用 HTTP 状态区分 ZIP 和 JSON 的行为。

相关测试只使用 `target/temp` 中的临时数据与本机随机端口：

```sh
cargo test -p mml-cloud --test archive
cargo test -p mml-cloud-server --lib --test protocol
cargo test -p mml-gamepad --lib
```

`protocol` 通过真实 HTTP 覆盖同一修订号的并发更新、跨存档的账户配额竞争，
以及关闭后重新初始化服务的存档、启用状态与用量持久化。
配额竞争失败后还会检查临时副本清理，以及释放空间后的重试。
中断替换的恢复标记另由存储单元测试验证。

## English

This standalone service follows ColorMC's SHA1 manifest and delta ZIP protocol, including
`cloud_delete.json`. Copy the example config, replace both placeholder keys with separate random
secrets of at least 16 characters, and run the command above. Quotas are per client key in bytes.
Relative data paths resolve against the config directory. Configuration changes require a restart.

Run `start.ps1` or `start.sh` for a one-step start: the first run writes `cloud-server.json` with
random keys, prints the connection link and starts serving. Existing configs are never overwritten.
Once running, the same console accepts management commands (`account list`, `account add --quota 2G`,
`space`, `help`); account and quota changes are reloaded immediately. Type `stop` or press
Ctrl+C to shut down.

Manage accounts and space without editing JSON by hand:

```sh
mml-cloud-server account list  --config cloud-server.json
mml-cloud-server account add   --config cloud-server.json --name friend --quota 2G
mml-cloud-server account quota --config cloud-server.json --key mml_xxx --quota 512M
mml-cloud-server account remove --config cloud-server.json --key mml_xxx [--purge]
mml-cloud-server account link  --config cloud-server.json NAME
mml-cloud-server space         --config cloud-server.json
mml-cloud-server key --count 2
```

Sizes accept `512M`, `1G` or plain bytes. `account add` prints the generated key and link;
`--purge` also deletes that account's stored data.

Use an HTTPS reverse proxy for access from other computers. Forward POST requests and custom
headers; allow bodies up to 256 MiB and requests lasting 300 seconds. Keep the data directory
private and stop the server before making a full directory backup.

Generate a connection link with `cargo run -p mml-cloud-server -- link cloud-server.json`
and paste it into the launcher's Resources → Saves → Save cloud sync. The link contains both keys;
treat it as a password. Save the connection, enable sync, and use the same client key and remote
instance UUID on each computer, or copy the instance link from one launcher and paste it on another.
Sync is manual and requires the game to be stopped. Instance configuration goes first: configs,
mods and game options under `.minecraft` are uploaded or pulled without touching worlds. Upload and
download then replace the destination world with the source contents, including deletions.
Downloads retain the previous local save under `cloud/<save-name>/<backup-uuid>/`; overwritten
instance files go to `cloud/instance/<backup-uuid>/`. Each cloud world has one complete mirror and
any number of complete backups under `backups/<world-sha1>/<backup-id>/`, each with a timestamp,
note and file list. Backups count against the same quota. Stop the game before restoring a backup.

Requests are limited to 256 MiB compressed, 1 GiB unpacked and 100,000 files per snapshot.
Different client keys are isolated. Quota failures leave the prior snapshot in place, and upload
revision checks reject concurrent changes. Interrupted replacements can be recovered on startup;
keep independent backups for disk failure or power loss.

The HTTP tests also cover concurrent updates from the same revision, quota competition between
different saves, staging cleanup and retry after freeing space. Restart tests close and recreate
the service against the same data directory, then verify saves, enabled states and storage usage.
Storage unit tests separately cover interrupted replacement recovery markers.
