# dusk-sub

自托管订阅聚合与配置分发服务，面向家庭 NAS + Tailscale 多设备同步。

- 后端：Rust（Axum + SQLite）
- 前端：React + Tailwind CSS + shadcn/ui
- 部署：Docker Compose 双容器

## 特性

- **原子快照回退**：按订阅源独立缓存于 SQLite，仅拉取成功且解析出有效节点时更新，失败自动保留旧快照
- **双更新模式**：支持定时自动拉取，以及针对短期失效链接的手动一次性拉取
- **客户端零回源**：设备拉取 `/sub/<token>/mihomo.yaml`、`/sub/<token>/loon.list`、`/sub/<token>/proxies.yaml` 直接读取本地快照
- **全协议支持**：Clash/Mihomo YAML 原样保留全部协议与字段；支持主流 Base64/URI 订阅解析及 Loon 原生节点输出

## 部署

```bash
docker compose up -d
```

打开 `http://<NAS_IP>:3080`。如需管理密码，在 `docker-compose.yml` 设置 `DUSK_ADMIN_PASSWORD`。

中国大陆拉取 GHCR 较慢时，可将 `docker-compose.yml` 中的 `ghcr.io` 替换为镜像源：
- 南京大学镜像：`ghcr.nju.edu.cn/mcxiaochenn/dusk-sub-{backend,frontend}:latest`
- DaoCloud 镜像：`ghcr.m.daocloud.io/mcxiaochenn/dusk-sub-{backend,frontend}:latest`

## 本地开发

```bash
# 后端
cd backend && cargo run

# 前端
cd frontend && pnpm install && pnpm dev
```

## 许可证

[MIT + No Capture License (MITNC-1.1)](LICENSE) © [辰渊尘 (ChenDusk)](https://blog.mcxiaochen.top)
