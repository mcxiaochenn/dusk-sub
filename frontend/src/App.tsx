import { useCallback, useEffect, useState } from "react";
import {
  AlertTriangle,
  ArrowUpRight,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  Download,
  Eye,
  GripVertical,
  Link2,
  LogOut,
  Moon,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  Sparkles,
  Square,
  Sun,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Input, Textarea } from "@/components/ui/input";
import { Label, Switch } from "@/components/ui/controls";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { SourceDialog } from "@/components/SourceDialog";
import { QuickPullDialog } from "@/components/QuickPullDialog";
import { NodesDialog } from "@/components/NodesDialog";
import {
  api,
  getSessionToken,
  setSessionToken,
  type FetchLog,
  type NodeSummary,
  type Settings,
  type Source,
  type SourceInput,
  type Template,
} from "@/lib/api";
import {
  copyToClipboard,
  formatCountdown,
  formatRelativeTime,
  parseUserinfo,
} from "@/lib/utils";

const LOG_LEVELS = ["all", "info", "warn", "error", "debug"] as const;
const UPDATE_CACHE_KEY = "dusk_sub_latest_release";

function compareSemver(a: string, b: string): number {
  const pa = a.replace(/^v/i, "").split(".").map((n) => Number(n) || 0);
  const pb = b.replace(/^v/i, "").split(".").map((n) => Number(n) || 0);
  for (let i = 0; i < 3; i++) {
    if ((pa[i] ?? 0) !== (pb[i] ?? 0)) return (pa[i] ?? 0) - (pb[i] ?? 0);
  }
  return 0;
}

function resolveNextPullIso(src: Source): string | null {
  if (src.next_pull_at) return src.next_pull_at;
  if (src.enabled === 0 || src.fetch_mode !== "auto") return null;
  const base = src.last_attempt_at || src.last_success_at;
  if (!base) return null;
  const ts = new Date(base).getTime() + Math.max(5, src.interval_minutes) * 60_000;
  return Number.isFinite(ts) ? new Date(ts).toISOString() : null;
}

export default function App() {
  const [dark, setDark] = useState(() => localStorage.getItem("dusk_theme") !== "light");
  const [authNeeded, setAuthNeeded] = useState(false);
  const [password, setPassword] = useState("");
  const [authError, setAuthError] = useState("");

  const [versionMismatch, setVersionMismatch] = useState<string | null>(null);
  const [latestRelease, setLatestRelease] = useState<{ tag: string; url: string } | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);

  const [sources, setSources] = useState<Source[]>([]);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [logs, setLogs] = useState<FetchLog[]>([]);
  const [logLevel, setLogLevel] = useState<string>("all");
  const [expandedLogId, setExpandedLogId] = useState<number | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);

  const [notice, setNotice] = useState<{ text: string; err?: boolean } | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [busyTplId, setBusyTplId] = useState<number | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());

  const [dragId, setDragId] = useState<number | null>(null);
  const [dragOverId, setDragOverId] = useState<number | null>(null);

  const [sourceDialogOpen, setSourceDialogOpen] = useState(false);
  const [editingSource, setEditingSource] = useState<Source | null>(null);
  const [quickPullSource, setQuickPullSource] = useState<Source | null>(null);
  const [previewState, setPreviewState] = useState<{ title: string; nodes: NodeSummary[] | null }>({
    title: "",
    nodes: null,
  });

  const [profileName, setProfileName] = useState("dusk-sub");
  const [globalRegex, setGlobalRegex] = useState("");
  const [dedupEnabled, setDedupEnabled] = useState(true);
  const [filterInvalid, setFilterInvalid] = useState(true);
  const [retentionDays, setRetentionDays] = useState("7");
  const [editingTpl, setEditingTpl] = useState<Record<number, { url: string; content: string }>>({});

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    localStorage.setItem("dusk_theme", dark ? "dark" : "light");
  }, [dark]);

  useEffect(() => {
    const timer = setInterval(() => setNowMs(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);

  const flash = (text: string, err = false) => {
    setNotice({ text, err });
    setTimeout(() => setNotice(null), 3200);
  };

  const loadAll = useCallback(
    async (levelOverride?: string) => {
      try {
        const lvl = levelOverride ?? logLevel;
        const [s, t, l, cfg] = await Promise.all([
          api.listSources(),
          api.listTemplates(),
          api.listLogs(lvl),
          api.getSettings(),
        ]);
        setSources(s);
        setTemplates(t);
        setLogs(l);
        setSettings(cfg);
        setProfileName(cfg.profile_name || "dusk-sub");
        setGlobalRegex(cfg.global_exclude_regex);
        setDedupEnabled(cfg.dedup_enabled);
        setFilterInvalid(cfg.filter_invalid_enabled);
        setRetentionDays(String(cfg.log_retention_days));
        setAuthNeeded(false);
      } catch (e) {
        if (e instanceof Error && e.message === "UNAUTHORIZED") {
          setAuthNeeded(true);
        } else {
          flash(e instanceof Error ? e.message : "加载失败", true);
        }
      }
    },
    [logLevel]
  );

  const checkReleaseUpdate = useCallback(async (force = false) => {
    setCheckingUpdate(true);
    try {
      if (!force) {
        const cached = sessionStorage.getItem(UPDATE_CACHE_KEY);
        if (cached) {
          const parsed = JSON.parse(cached) as { ts: number; tag: string; url: string };
          if (Date.now() - parsed.ts < 3600_000) {
            if (compareSemver(parsed.tag, __APP_VERSION__) > 0) {
              setLatestRelease({ tag: parsed.tag, url: parsed.url });
            }
            return;
          }
        }
      }
      const res = await fetch("https://api.github.com/repos/mcxiaochenn/dusk-sub/releases/latest");
      if (!res.ok) return;
      const data = (await res.json()) as { tag_name?: string; html_url?: string };
      if (data.tag_name && data.html_url) {
        sessionStorage.setItem(
          UPDATE_CACHE_KEY,
          JSON.stringify({ ts: Date.now(), tag: data.tag_name, url: data.html_url })
        );
        if (compareSemver(data.tag_name, __APP_VERSION__) > 0) {
          setLatestRelease({ tag: data.tag_name, url: data.html_url });
          if (force) flash(`发现新版本 ${data.tag_name}`);
        } else {
          setLatestRelease(null);
          if (force) flash("已是最新版本");
        }
      }
    } catch {
      if (force) flash("检查更新失败", true);
    } finally {
      setCheckingUpdate(false);
    }
  }, []);

  useEffect(() => {
    api
      .getVersion()
      .then((be) => {
        const beCommit = (be.commit || "dev").slice(0, 7);
        const feCommit = __BUILD_COMMIT__;
        const versionDiff = be.version !== __APP_VERSION__;
        const commitDiff = feCommit !== "dev" && beCommit !== "dev" && feCommit !== beCommit;
        if (versionDiff || commitDiff) {
          setVersionMismatch(
            `前端 v${__APP_VERSION__} (${feCommit}) / 后端 v${be.version} (${beCommit})`
          );
        } else {
          setVersionMismatch(null);
        }
      })
      .catch(() => {
        setVersionMismatch(`前端 v${__APP_VERSION__} (${__BUILD_COMMIT__}) / 后端为旧版镜像`);
      });

    checkReleaseUpdate(false);
  }, [checkReleaseUpdate]);

  useEffect(() => {
    api
      .authStatus()
      .then((res) => {
        if (res.auth_enabled && !getSessionToken()) {
          setAuthNeeded(true);
        } else {
          loadAll();
        }
      })
      .catch(() => loadAll());
  }, [loadAll]);

  // 有异步拉取任务进行中时每 1.5s 轮询状态
  const hasActivePull = sources.some((s) => s.pulling);
  useEffect(() => {
    if (!hasActivePull) return;
    const id = setInterval(() => {
      loadAll();
    }, 1500);
    return () => clearInterval(id);
  }, [hasActivePull, loadAll]);

  async function handleLogin(e: React.FormEvent) {
    e.preventDefault();
    setAuthError("");
    try {
      const res = await api.login(password);
      if (res.token) setSessionToken(res.token);
      setPassword("");
      await loadAll();
    } catch {
      setAuthError("密码错误");
    }
  }

  async function handleCopy(key: string, text: string) {
    const ok = await copyToClipboard(text);
    if (ok) {
      setCopiedKey(key);
      flash("已复制");
      setTimeout(() => setCopiedKey(null), 1500);
    } else {
      flash("复制失败", true);
    }
  }

  async function handleSaveSource(data: SourceInput) {
    if (editingSource) {
      await api.updateSource(editingSource.id, data);
      flash("已更新");
    } else {
      await api.createSource(data);
      flash(data.url ? "已添加，开始首次拉取" : "已添加");
    }
    await loadAll();
  }

  async function handlePull(id: number, body?: { override_url?: string; raw_content?: string }) {
    try {
      const res = await api.pullSource(id, body);
      flash(res.message, !res.ok);
      await loadAll();
    } catch (e) {
      flash(e instanceof Error ? e.message : "拉取失败", true);
    }
  }

  async function handleCancelPull(id: number) {
    try {
      const res = await api.cancelPull(id);
      flash(res.message, !res.ok);
      await loadAll();
    } catch (e) {
      flash(e instanceof Error ? e.message : "取消失败", true);
    }
  }

  async function handleDrop(targetId: number) {
    if (dragId === null || dragId === targetId) {
      setDragId(null);
      setDragOverId(null);
      return;
    }
    const list = [...sources];
    const fromIdx = list.findIndex((s) => s.id === dragId);
    const toIdx = list.findIndex((s) => s.id === targetId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [moved] = list.splice(fromIdx, 1);
    list.splice(toIdx, 0, moved);
    setSources(list);
    setDragId(null);
    setDragOverId(null);
    try {
      await api.reorderSources(list.map((s) => s.id));
    } catch {
      await loadAll();
    }
  }

  async function handleExportLogs() {
    try {
      const blob = await api.exportLogsBlob();
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `dusk-sub-logs-${new Date().toISOString().slice(0, 10)}.json`;
      a.click();
      URL.revokeObjectURL(url);
    } catch {
      flash("导出失败", true);
    }
  }

  async function handlePullTemplate(id: number) {
    setBusyTplId(id);
    try {
      const res = await api.pullTemplate(id);
      flash(res.message, !res.ok);
      await loadAll();
    } finally {
      setBusyTplId(null);
    }
  }

  async function handlePreview(src: Source) {
    const res = await api.previewNodes(src.id);
    setPreviewState({ title: src.name, nodes: res.nodes });
  }

  if (authNeeded) {
    return (
      <div className="flex min-h-screen items-center justify-center p-4">
        <Card className="w-full max-w-xs">
          <CardContent className="pt-5">
            <form onSubmit={handleLogin} className="grid gap-3">
              <div className="flex items-center gap-2 text-sm font-semibold">
                <img src="/favicon.svg" alt="" className="h-5 w-5" />
                dusk-sub
              </div>
              <Input
                type="password"
                placeholder="管理密码"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                autoFocus
              />
              {authError && <div className="text-xs text-destructive">{authError}</div>}
              <Button type="submit" className="w-full">
                登录
              </Button>
            </form>
          </CardContent>
        </Card>
      </div>
    );
  }

  const origin = window.location.origin;
  const subBase = settings ? `${origin}/sub/${settings.sub_token}` : "";
  const totalNodes = sources.filter((s) => s.enabled !== 0).reduce((a, b) => a + b.node_count, 0);
  const nextTickLabel = formatCountdown(settings?.next_scheduler_tick_at ?? null, nowMs);

  return (
    <div className="mx-auto flex min-h-screen max-w-4xl flex-col px-4 py-6">
      <header className="mb-5 flex items-center justify-between">
        <div className="flex items-center gap-2.5">
          <img src="/favicon.svg" alt="dusk-sub" className="h-7 w-7 rounded-md" />
          <div className="flex items-baseline gap-2.5">
            <h1 className="text-base font-semibold tracking-tight">dusk-sub</h1>
            <span className="text-xs text-muted-foreground">
              {sources.filter((s) => s.enabled !== 0).length} 源 · {totalNodes} 节点
            </span>
          </div>
        </div>
        <div className="flex items-center gap-2">
          {notice && (
            <Badge variant={notice.err ? "destructive" : "success"} className="max-w-60 truncate">
              {notice.text}
            </Badge>
          )}
          <Button variant="ghost" size="icon" onClick={() => setDark((d) => !d)}>
            {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </Button>
          {settings?.auth_enabled && (
            <Button
              variant="ghost"
              size="icon"
              title="退出登录"
              onClick={() => {
                setSessionToken(null);
                setAuthNeeded(true);
              }}
            >
              <LogOut className="h-4 w-4" />
            </Button>
          )}
        </div>
      </header>

      {versionMismatch && (
        <div className="mb-4 flex items-center gap-2 rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-2 text-xs text-amber-600 dark:text-amber-400">
          <AlertTriangle className="h-4 w-4 shrink-0" />
          <span>前后端版本不一致：{versionMismatch}，请重新拉取双镜像并重启容器</span>
        </div>
      )}

      {settings && (
        <div className="mb-5 flex flex-wrap items-center gap-2 rounded-lg border bg-card px-3 py-2.5">
          <span className="mr-auto text-xs font-medium text-muted-foreground">分发地址</span>
          <Button
            variant="default"
            size="sm"
            onClick={() => handleCopy("auto", subBase)}
          >
            {copiedKey === "auto" ? (
              <Check className="h-3.5 w-3.5" />
            ) : (
              <Sparkles className="h-3.5 w-3.5" />
            )}
            自适应
          </Button>
          {(
            [
              ["mihomo", "Mihomo", `${subBase}/mihomo.yaml`],
              ["loon", "Loon", `${subBase}/loon.list`],
              ["proxies", "Proxies", `${subBase}/proxies.yaml`],
            ] as const
          ).map(([key, label, url]) => (
            <Button
              key={key}
              variant="outline"
              size="sm"
              onClick={() => handleCopy(key, url)}
            >
              {copiedKey === key ? (
                <Check className="h-3.5 w-3.5 text-emerald-500" />
              ) : (
                <Copy className="h-3.5 w-3.5" />
              )}
              {label}
            </Button>
          ))}
        </div>
      )}

      <main className="flex-1">
        <Tabs defaultValue="sources">
          <div className="mb-4 flex items-center justify-between">
            <TabsList>
              <TabsTrigger value="sources">订阅源</TabsTrigger>
              <TabsTrigger value="templates">模板</TabsTrigger>
              <TabsTrigger value="logs">日志</TabsTrigger>
              <TabsTrigger value="settings">设置</TabsTrigger>
            </TabsList>
            <Button
              size="sm"
              onClick={() => {
                setEditingSource(null);
                setSourceDialogOpen(true);
              }}
            >
              <Plus className="h-3.5 w-3.5" />
              新增
            </Button>
          </div>

          <TabsContent value="sources" className="grid gap-2.5">
            {sources.length === 0 ? (
              <Card>
                <CardContent className="py-10 text-center text-xs text-muted-foreground">
                  暂无订阅源
                </CardContent>
              </Card>
            ) : (
              sources.map((src) => {
                const ui = parseUserinfo(src.sub_userinfo);
                const countdown = formatCountdown(resolveNextPullIso(src), nowMs);
                return (
                  <Card
                    key={src.id}
                    draggable
                    onDragStart={() => setDragId(src.id)}
                    onDragOver={(e) => {
                      e.preventDefault();
                      setDragOverId(src.id);
                    }}
                    onDragLeave={() => setDragOverId((prev) => (prev === src.id ? null : prev))}
                    onDrop={() => handleDrop(src.id)}
                    onDragEnd={() => {
                      setDragId(null);
                      setDragOverId(null);
                    }}
                    className={[
                      src.enabled === 0 ? "opacity-60" : "",
                      dragOverId === src.id && dragId !== src.id ? "ring-1 ring-primary" : "",
                      "transition-shadow",
                    ].join(" ")}
                  >
                    <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                      <div className="flex min-w-0 items-start gap-2.5">
                        <GripVertical className="mt-0.5 h-4 w-4 shrink-0 cursor-grab text-muted-foreground/50 active:cursor-grabbing" />
                        <div className="min-w-0 space-y-1">
                          <div className="flex flex-wrap items-center gap-2">
                            <span className="text-sm font-medium">{src.name}</span>
                            {src.prefix && (
                              <span className="rounded bg-secondary/70 px-1.5 py-0.5 text-[11px] font-medium text-muted-foreground">
                                {src.prefix.trim()}
                              </span>
                            )}
                            <Badge variant="secondary">
                              {src.fetch_mode === "manual"
                                ? "手动"
                                : `自动 · ${Math.round(src.interval_minutes / 60)}h`}
                            </Badge>
                            <Badge variant={src.node_count > 0 ? "success" : "secondary"}>
                              {src.node_count} 节点
                            </Badge>
                            {src.pulling && (
                              <Badge variant="outline" className="gap-1">
                                <RefreshCw className="h-3 w-3 animate-spin" />
                                拉取中
                              </Badge>
                            )}
                            {src.last_error && !src.pulling && (
                              <Badge variant="warning" title={src.last_error}>
                                已回退缓存
                              </Badge>
                            )}
                          </div>
                          <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                            <span>更新：{formatRelativeTime(src.last_success_at)}</span>
                            {countdown && <span>下次：{countdown}</span>}
                            {ui && <span>{ui}</span>}
                            {src.last_error && (
                              <span className="truncate text-destructive">{src.last_error}</span>
                            )}
                          </div>
                        </div>
                      </div>

                      <div className="flex shrink-0 flex-wrap items-center gap-1.5 pl-6 sm:pl-0">
                        <Switch
                          checked={src.enabled !== 0}
                          onCheckedChange={async (checked) => {
                            await api.updateSource(src.id, { enabled: checked });
                            await loadAll();
                          }}
                        />
                        {src.pulling ? (
                          <Button
                            variant="destructive"
                            size="sm"
                            onClick={() => handleCancelPull(src.id)}
                          >
                            <Square className="h-3 w-3 fill-current" />
                            取消
                          </Button>
                        ) : (
                          <>
                            {src.fetch_mode === "auto" && (
                              <Button
                                variant="outline"
                                size="sm"
                                onClick={() => handlePull(src.id)}
                              >
                                <RefreshCw className="h-3.5 w-3.5" />
                                拉取
                              </Button>
                            )}
                            <Button
                              variant="outline"
                              size="sm"
                              onClick={() => setQuickPullSource(src)}
                            >
                              <Link2 className="h-3.5 w-3.5" />
                              临时拉取
                            </Button>
                          </>
                        )}
                        <Button variant="ghost" size="icon" onClick={() => handlePreview(src)}>
                          <Eye className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          variant="ghost"
                          size="icon"
                          onClick={() => {
                            setEditingSource(src);
                            setSourceDialogOpen(true);
                          }}
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </Button>
                        <Button
                          variant="ghost"
                          size="icon"
                          onClick={async () => {
                            await api.deleteSource(src.id);
                            flash("已删除");
                            await loadAll();
                          }}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </div>
                    </CardContent>
                  </Card>
                );
              })
            )}
          </TabsContent>

          <TabsContent value="templates" className="grid gap-3">
            {templates.map((tpl) => {
              const draft = editingTpl[tpl.id] ?? { url: tpl.url, content: tpl.cached_content };
              const pulling = busyTplId === tpl.id;
              return (
                <Card key={tpl.id}>
                  <CardContent className="grid gap-3 p-4">
                    <div className="flex items-center justify-between">
                      <div className="flex items-center gap-2">
                        <span className="text-sm font-medium">{tpl.name}</span>
                        <Badge variant="secondary">{tpl.kind}</Badge>
                        <span className="text-xs text-muted-foreground">
                          {formatRelativeTime(tpl.last_success_at)}
                        </span>
                      </div>
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={pulling}
                        onClick={() => handlePullTemplate(tpl.id)}
                      >
                        <RefreshCw className={`h-3.5 w-3.5 ${pulling ? "animate-spin" : ""}`} />
                        拉取
                      </Button>
                    </div>
                    <div className="grid gap-1.5">
                      <Label>远程地址</Label>
                      <Input
                        value={draft.url}
                        onChange={(e) =>
                          setEditingTpl((prev) => ({
                            ...prev,
                            [tpl.id]: { ...draft, url: e.target.value },
                          }))
                        }
                      />
                    </div>
                    <div className="grid gap-1.5">
                      <Label>本地缓存（{draft.content.length} 字节）</Label>
                      <Textarea
                        value={draft.content}
                        onChange={(e) =>
                          setEditingTpl((prev) => ({
                            ...prev,
                            [tpl.id]: { ...draft, content: e.target.value },
                          }))
                        }
                        className="min-h-32 font-mono text-xs"
                      />
                    </div>
                    {tpl.last_error && (
                      <div className="text-xs text-destructive">{tpl.last_error}</div>
                    )}
                    <div className="flex justify-end">
                      <Button
                        size="sm"
                        onClick={async () => {
                          await api.updateTemplate(tpl.id, {
                            url: draft.url,
                            cached_content: draft.content,
                          });
                          flash("模板已保存");
                          await loadAll();
                        }}
                      >
                        保存
                      </Button>
                    </div>
                  </CardContent>
                </Card>
              );
            })}
          </TabsContent>

          <TabsContent value="logs" className="grid gap-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-1.5">
                {LOG_LEVELS.map((lvl) => (
                  <Button
                    key={lvl}
                    size="sm"
                    variant={logLevel === lvl ? "default" : "outline"}
                    className="h-7 px-2.5 text-xs uppercase"
                    onClick={() => {
                      setLogLevel(lvl);
                      loadAll(lvl);
                    }}
                  >
                    {lvl === "all" ? "全部" : lvl}
                  </Button>
                ))}
              </div>
              <div className="flex items-center gap-2">
                {nextTickLabel && (
                  <span className="text-xs text-muted-foreground">巡检：{nextTickLabel}</span>
                )}
                <Button variant="outline" size="sm" onClick={() => loadAll()}>
                  <RefreshCw className="h-3.5 w-3.5" />
                  刷新
                </Button>
                <Button variant="outline" size="sm" onClick={handleExportLogs}>
                  <Download className="h-3.5 w-3.5" />
                  导出
                </Button>
              </div>
            </div>

            <Card>
              <div className="divide-y">
                {logs.length === 0 ? (
                  <div className="py-10 text-center text-xs text-muted-foreground">暂无日志</div>
                ) : (
                  logs.map((log) => {
                    const expanded = expandedLogId === log.id;
                    const hasDetail = !!log.detail;
                    const levelVariant =
                      log.level === "error"
                        ? "destructive"
                        : log.level === "warn"
                        ? "warning"
                        : log.level === "info"
                        ? "success"
                        : "secondary";
                    return (
                      <div key={log.id} className="text-xs">
                        <div
                          onClick={() =>
                            hasDetail && setExpandedLogId(expanded ? null : log.id)
                          }
                          className={`flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 ${
                            hasDetail ? "cursor-pointer hover:bg-muted/40" : ""
                          }`}
                        >
                          <div className="flex min-w-0 items-center gap-2">
                            {hasDetail ? (
                              expanded ? (
                                <ChevronDown className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
                              ) : (
                                <ChevronRight className="h-3.5 w-3.5 shrink-0 text-muted-foreground" />
                              )
                            ) : (
                              <span className="w-3.5 shrink-0" />
                            )}
                            <Badge variant={levelVariant} className="uppercase text-[10px]">
                              {log.level}
                            </Badge>
                            <span className="font-medium">{log.target_name}</span>
                            <span className="truncate text-muted-foreground">{log.message}</span>
                          </div>
                          <span className="shrink-0 text-muted-foreground">
                            {formatRelativeTime(log.created_at)}
                          </span>
                        </div>
                        {expanded && hasDetail && (
                          <div className="border-t bg-muted/30 px-4 py-3">
                            <div className="mb-1.5 flex items-center justify-between">
                              <span className="text-[11px] text-muted-foreground">
                                原始响应 / 详情
                              </span>
                              <Button
                                variant="ghost"
                                size="sm"
                                className="h-6 px-2 text-[11px]"
                                onClick={() => handleCopy(`log-${log.id}`, log.detail)}
                              >
                                <Copy className="h-3 w-3" />
                                复制
                              </Button>
                            </div>
                            <pre className="max-h-64 overflow-auto whitespace-pre-wrap break-all rounded-md border bg-background p-2.5 font-mono text-[11px] text-foreground/90">
                              {log.detail}
                            </pre>
                          </div>
                        )}
                      </div>
                    );
                  })
                )}
              </div>
            </Card>
          </TabsContent>

          <TabsContent value="settings">
            <Card>
              <CardContent className="grid gap-4 p-4">
                <div className="grid gap-1.5">
                  <Label>配置名称</Label>
                  <Input
                    value={profileName}
                    onChange={(e) => setProfileName(e.target.value)}
                    placeholder="dusk-sub"
                  />
                </div>

                <div className="grid gap-1.5">
                  <Label>分发 Token</Label>
                  <div className="flex gap-2">
                    <Input readOnly value={settings?.sub_token ?? ""} className="font-mono text-xs" />
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={async () => {
                        const next = await api.rotateToken();
                        setSettings(next);
                        flash("Token 已重置");
                        await loadAll();
                      }}
                    >
                      <RotateCcw className="h-3.5 w-3.5" />
                      重置
                    </Button>
                  </div>
                </div>

                <div className="grid gap-1.5">
                  <Label>全局排除正则</Label>
                  <Input
                    value={globalRegex}
                    onChange={(e) => setGlobalRegex(e.target.value)}
                    className="font-mono text-xs"
                  />
                </div>

                <div className="grid grid-cols-2 gap-4">
                  <div className="flex items-center justify-between rounded-md border px-3 py-2">
                    <Label>节点去重</Label>
                    <Switch checked={dedupEnabled} onCheckedChange={setDedupEnabled} />
                  </div>
                  <div className="flex items-center justify-between rounded-md border px-3 py-2">
                    <Label>过滤非法节点</Label>
                    <Switch checked={filterInvalid} onCheckedChange={setFilterInvalid} />
                  </div>
                </div>

                <div className="grid gap-1.5">
                  <Label>日志保留时长</Label>
                  <Select value={retentionDays} onValueChange={setRetentionDays}>
                    <SelectTrigger className="w-40">
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="1">1 天</SelectItem>
                      <SelectItem value="3">3 天</SelectItem>
                      <SelectItem value="7">7 天</SelectItem>
                      <SelectItem value="30">30 天</SelectItem>
                    </SelectContent>
                  </Select>
                </div>

                <div className="flex justify-end gap-2">
                  <Button
                    variant="outline"
                    size="sm"
                    onClick={async () => {
                      const next = await api.resetSettings();
                      setSettings(next);
                      setProfileName(next.profile_name || "dusk-sub");
                      setGlobalRegex(next.global_exclude_regex);
                      setDedupEnabled(next.dedup_enabled);
                      setFilterInvalid(next.filter_invalid_enabled);
                      setRetentionDays(String(next.log_retention_days));
                      flash("已恢复默认");
                      await loadAll();
                    }}
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                    恢复默认
                  </Button>
                  <Button
                    size="sm"
                    onClick={async () => {
                      const next = await api.updateSettings({
                        profile_name: profileName,
                        global_exclude_regex: globalRegex,
                        dedup_enabled: dedupEnabled,
                        filter_invalid_enabled: filterInvalid,
                        log_retention_days: Number(retentionDays) || 7,
                      });
                      setSettings(next);
                      flash("已保存");
                    }}
                  >
                    保存
                  </Button>
                </div>
              </CardContent>
            </Card>
          </TabsContent>
        </Tabs>
      </main>

      <footer className="mt-10 flex flex-wrap items-center justify-between gap-2 border-t pt-4 text-xs text-muted-foreground">
        <div className="flex items-center gap-3">
          <a
            href="https://github.com/mcxiaochenn/dusk-sub"
            target="_blank"
            rel="noreferrer"
            className="hover:text-foreground transition-colors"
          >
            GitHub
          </a>
          <span>·</span>
          <a
            href="https://blog.mcxiaochen.top"
            target="_blank"
            rel="noreferrer"
            className="hover:text-foreground transition-colors"
          >
            辰渊尘の博客
          </a>
          <span>·</span>
          <span>MITNC-1.1</span>
        </div>
        <div className="flex items-center gap-2.5">
          <span className="font-mono text-[11px]">
            v{__APP_VERSION__} ({__BUILD_COMMIT__})
          </span>
          {latestRelease ? (
            <a
              href={latestRelease.url}
              target="_blank"
              rel="noreferrer"
              className="inline-flex items-center gap-0.5 rounded bg-emerald-500/15 px-1.5 py-0.5 text-[11px] font-medium text-emerald-600 hover:bg-emerald-500/25 dark:text-emerald-400"
            >
              新版本 {latestRelease.tag}
              <ArrowUpRight className="h-3 w-3" />
            </a>
          ) : (
            <button
              type="button"
              disabled={checkingUpdate}
              onClick={() => checkReleaseUpdate(true)}
              className="cursor-pointer hover:text-foreground transition-colors disabled:opacity-50"
            >
              {checkingUpdate ? "检查中..." : "检查更新"}
            </button>
          )}
        </div>
      </footer>

      <SourceDialog
        open={sourceDialogOpen}
        onOpenChange={setSourceDialogOpen}
        initial={editingSource}
        onSubmit={handleSaveSource}
      />

      <QuickPullDialog
        source={quickPullSource}
        onClose={() => setQuickPullSource(null)}
        onPull={handlePull}
      />

      <NodesDialog
        title={previewState.title}
        nodes={previewState.nodes}
        onClose={() => setPreviewState({ title: "", nodes: null })}
      />
    </div>
  );
}
