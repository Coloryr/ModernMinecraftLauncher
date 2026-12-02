# 存档云同步使用说明

本文对应两条链路：

- 服务端：仓库里的独立服务 `mml-cloud-server`
- 启动器：资源管理 → 存档 → **存档云同步**

云同步会先同步实例配置、模组与材质包，再同步存档本身。每份存档在云端保留一份完整镜像，
另外可以手动追加多份完整备份。

## 云服务器列表

设置窗口 → **云同步** → 右上角「添加服务器」，下拉选择类型：

| 类型 | 需要填写 | 用途 |
| --- | --- | --- |
| MML 服务器 key | 服务端生成的 `mmlcloud://` 连接链接 | 存档云同步 |
| OpenList | 服务器地址 + Token 或用户名 / 密码 | 文件源窗口浏览与下载 |
| OneDrive | 点「登录 OneDrive」走微软设备码登录 | 文件源窗口浏览与下载 |

三类共用一份列表，存在账户目录下的 `cloud.json`（与 `auth.json` 同级）：

- Windows：`%LOCALAPPDATA%\mml\cloud.json`
- Linux / macOS：`~/.local/share/mml/cloud.json`

每条显示名称、容量占用、可用状态与链接状态，右侧是移除按钮：MML 条目会查配额与连通性，
OpenList / OneDrive 只查连通性，容量显示为「—」。列表里的 MML 条目才能在云同步窗口标题栏选中；
OpenList / OneDrive 条目的「浏览文件」打开文件源窗口。
旧版 `integrations.json` 里的服务器列表不再读取，需要重新添加。

## 一、服务端部署

### 1. 准备配置

复制示例：

```sh
cp mml-cloud-server/cloud-server.example.json mml-cloud-server/cloud-server.json
```

最少要改两处：

| 字段 | 说明 |
| --- | --- |
| `ServerKey` | 所有客户端共用的服务器密钥，至少 16 个字符 |
| `Clients` | 客户端密钥 → 配额字节数；每个客户端密钥对应一个独立账户 |

跨电脑使用还要填：

| 字段 | 说明 |
| --- | --- |
| `PublicUrl` | 对外访问地址，如 `https://cloud.example.com`；生成连接链接时用它 |
| `Listen` | 监听地址；默认 `127.0.0.1:48080`，只给本机用 |

配置是普通 UTF-8 JSON，**不要带 BOM**。相对 `DataDir` 以配置文件所在目录为基准。

### 2. 启动

Windows：

```powershell
.\mml-cloud-server\start.ps1
```

Linux / macOS：

```bash
bash mml-cloud-server/start.sh
```

第一次运行会自动生成配置、随机服务器密钥与一个客户端密钥，打印连接链接后直接启动。
已有配置不会被覆盖。

也可以手工运行：

```sh
cargo run -p mml-cloud-server -- serve --config mml-cloud-server/cloud-server.json
```

### 3. 生成连接链接

配置就绪后：

```sh
cargo run -p mml-cloud-server -- link --config mml-cloud-server/cloud-server.json
```

会为每个客户端密钥打印一条：

```text
mmlcloud://connect?d=...
```

只给某一个密钥生成：

```sh
cargo run -p mml-cloud-server -- link --config mml-cloud-server/cloud-server.json --client mml_xxx
```

链接里包含服务器地址、服务器密钥与客户端密钥，按密码对待，不要发到公开频道。

### 4. 账户与空间管理

服务运行时，控制台可以直接输入：

```text
account list
account add
account add --name 同学 --quota 2G
account quota --key mml_xxx --quota 512M
account remove --key mml_xxx
account remove --key mml_xxx --purge
space
link 同学
key --count 2
stop
```

- `account add` 在控制台里会依次提示名称与配额；也可以一行写完。
- `account remove` 默认保留云端数据；`--purge` 连数据一起删除。
- `space` 显示总占用、总配额与每个账户的用量。
- `link 名称或密钥` 输出一行裸链接，可直接粘贴进启动器。
- `stop` 优雅关闭服务；Ctrl+C 也可以。
- 控制台修改账户与配额后立即热加载，不需要重启。
- 监听地址与 `DataDir` 改了需要重启。

离线命令同样可用，例如：

```sh
cargo run -p mml-cloud-server -- account list --config mml-cloud-server/cloud-server.json
```

### 5. 反向代理

跨电脑使用时在前面配置 HTTPS 反向代理：

- 转发 POST、`serverkey` / `clientkey` 头与请求体；
- 请求体上限至少 256 MiB，请求最长 300 秒；
- 不要把 `DataDir` 配成静态网站目录；
- 同一数据目录只允许一个服务进程。

## 二、启动器使用

### 1. 添加服务器

打开设置 → **云同步**：

1. 粘贴服务端生成的连接链接；
2. 可改显示名；
3. 点「添加服务器」。

添加后可以测试、移除。连接参数存在 `integrations.json`，不在前端缓存。

### 2. 打开云同步窗口

两个入口：

- 资源管理 → 存档 → **存档云同步**
- 主窗口实例右键 → **云同步**

窗口标题栏选择：

- 云同步服务器
- 游戏实例

### 3. 新建或绑定云端实例

云端还没有这个实例时，窗口显示两个按钮：

- **新建云端实例**：生成一个新的云端实例 UUID，在服务端建立并启用，然后把它和本地实例绑定。
- **绑定已有实例**：填入另一台电脑创建时用的云端实例 UUID。

绑定关系存在实例自己的 `gui_setting.json`：

```json
{
  "Cloud": {
    "Server": "<云同步服务器 id>",
    "RemoteUuid": "<云端实例 UUID>"
  }
}
```

旧版全局 `integrations.json` 的绑定会在第一次打开该实例的云同步时自动迁移。

### 4. 实例同步

在存档同步之前，先把实例内容同步到云端：

- `.minecraft/config`
- `.minecraft/defaultconfigs`
- `.minecraft/kubejs`
- `.minecraft/scripts`
- `.minecraft/mods`
- `.minecraft/resourcepacks`
- `.minecraft/options.txt` / `optionsof.txt`
- `.minecraft/servers.dat`

不含存档、日志与缓存。实例同步是差异上传，云端保留文件清单与修订号；下载时只覆盖这些路径，
被覆盖或删除的本地旧文件保留在实例备份目录的 `cloud/instance/<备份 UUID>/`。

### 5. 存档同步

启动器要求先退出游戏。对具体存档：

- **上传**：云端变为本地当前内容，云端独有文件也会删除。
- **下载**：本地变为云端当前内容，本地独有文件也会删除；原目录保留在
  `backup/cloud/<存档目录>/<备份 UUID>/`。
- **删除云端**：本地存档保留。

存档上传与下载前会**自动先做一次实例同步**，顺序固定为
「实例 → 配置与材质包 → 存档」。删除存档不触发实例同步。

### 6. 存档备份

对已上传的存档可以：

- **上传当前存档为备份**：追加一份完整快照，带备注、上传时间、大小与文件数；
- **还原**：把某份备份应用回本地存档，原存档保留在下载前备份目录；
- **删除备份**。

备份与当前镜像共用账户配额，上传前会检查空间。

### 7. 云端存档信息

存档列表显示：

- 存档图标
- 云端更新时间
- 展开后的大小与文件数
- 已上传的备份份数

备份列表显示上传时间、备注、大小与文件数。

### 8. 换电脑或被删除后下载实例

实例上传过配置后，可以在另一台电脑或本地实例删除后重建：

1. 打开「添加实例」窗口；
2. 添加过云同步服务器时，页签最右侧有「云同步实例」；
3. 选服务器与云端实例；
4. 确认实例名与分组，点「下载实例」。

启动器会拉回实例配置快照里的 `game.json`、config、mods、resourcepacks、options 等内容，
按 `game.json` 重建实例，并把新实例绑定到该云端 UUID。

已经在本机绑定过的云端实例会显示「已存在」，不能重复下载；要重新下载，先删除本地实例
（云绑定随实例目录一起删除），或换一台没有绑定过的电脑。

## 三、存储与限制

- 单次压缩包最多 256 MiB；
- 一个快照展开后最多 1 GiB；
- 单快照最多 100,000 个文件；
- 每份存档一份完整镜像，备份是额外完整快照，都占配额；
- 暂停同步只停用实例，不删除云端数据；
- 同一实例同步期间不能启动游戏，也不能重复同步；
- 服务端按客户端密钥隔离数据，不同密钥互相看不到。

## 四、常见问题

**链接粘贴后提示参数无效？**

链接必须完整以 `mmlcloud://connect?d=` 开头。单独的 `mml_...` 是客户端密钥，
只能填到某台服务器的「客户端密钥」，不能当链接用。

**提示密钥被拒绝？**

检查服务器 `ServerKey`、客户端密钥是否在 `Clients` 里，以及服务端是否重启过。

**上传提示空间不足？**

用 `space` 看账户用量，`account quota` 调大配额，或删除旧备份 / 旧存档。

**下载后本地多出文件？**

下载是“以云端为准”的镜像同步，云端没有的本地文件会被移走；旧内容在下载前备份目录。

**服务端改了账户但启动器没反应？**

控制台修改会热加载；如果改的是配置文件本身，需要重启服务端。
