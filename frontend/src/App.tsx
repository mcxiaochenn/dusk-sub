import { useCallback, useEffect, useState } from "react";
import {
  Check,
  Copy,
  Eye,
  Link2,
  Moon,
  Pencil,
  Plus,
  RefreshCw,
  RotateCcw,
  Sun,
  Trash2,
} from "lucide-react";
import { Button } from "@/components/ui/button";
import { Card, CardContent } from "@/components/ui/card";
import { Badge } from "@/components/ui/badge";
import { Input, Textarea } from "@/components/ui/input";
import { Label, Switch } from "@/components/ui/controls";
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
import { formatRelativeTime, parseUserinfo } from "@/lib/utils";

export default function App() {
  const [dark, setDark] = useState(() => localStorage.getItem("dusk_theme") === "dark");
  const [authNeeded, setAuthNeeded] = useState(false);
  const [password, setPassword] = useState("");
  const [authError, setAuthError] = useState("");

  const [sources, setSources] = useState<Source[]>([]);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [logs, setLogs] = useState<FetchLog[]>([]);
  const [settings, setSettings] = useState<Settings | null>(null);

  const [notice, setNotice] = useState<{ text: string; err?: boolean } | null>(null);
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const [sourceDialogOpen, setSourceDialogOpen] = useState(false);
  const [editingSource, setEditingSource] = useState<Source | null>(null);
  const [quickPullSource, setQuickPullSource] = useState<Source | null>(null);
  const [previewState, setPreviewState] = useState<{ title: string; nodes: NodeSummary[] | null }>({
    title: "",
    nodes: null,
  });

  const [globalRegex, setGlobalRegex] = useState("");
  const [dedupEnabled, setDedupEnabled] = useState(true);
  const [editingTpl, setEditingTpl] = useState<Record<number, { url: string; content: string }>>({});

  useEffect(() => {
    document.documentElement.classList.toggle("dark", dark);
    localStorage.setItem("dusk_theme", dark ? "dark" : "light");
  }, [dark]);

  const flash = (text: string, err = false) => {
    setNotice({ text, err });
    setTimeout(() => setNotice(null), 3200);
  };

  const loadAll = useCallback(async () => {
    try {
      const [s, t, l, cfg] = await Promise.all([
        api.listSources(),
        api.listTemplates(),
        api.listLogs(),
        api.getSettings(),
      ]);
      setSources(s);
      setTemplates(t);
      setLogs(l);
      setSettings(cfg);
      setGlobalRegex(cfg.global_exclude_regex);
      setDedupEnabled(cfg.dedup_enabled);
      setAuthNeeded(false);
    } catch (e) {
      if (e instanceof Error && e.message === "UNAUTHORIZED") {
        setAuthNeeded(true);
      } else {
        flash(e instanceof Error ? e.message : "加载失败", true);
      }
    }
  }, []);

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

  function copyText(key: string, text: string) {
    navigator.clipboard.writeText(text);
    setCopiedKey(key);
    setTimeout(() => setCopiedKey(null), 1500);
  }

  async function handleSaveSource(data: SourceInput) {
    if (editingSource) {
      await api.updateSource(editingSource.id, data);
      flash("已更新");
    } else {
      await api.createSource(data);
      flash("已添加");
    }
    await loadAll();
  }

  async function handlePull(id: number, body?: { override_url?: string; raw_content?: string }) {
    setBusyId(`src-${id}`);
    try {
      const res = await api.pullSource(id, body);
      flash(res.message, !res.ok);
      await loadAll();
    } catch (e) {
      flash(e instanceof Error ? e.message : "拉取失败", true);
    } finally {
      setBusyId(null);
    }
  }

  async function handlePullTemplate(id: number) {
    setBusyId(`tpl-${id}`);
    try {
      const res = await api.pullTemplate(id);
      flash(res.message, !res.ok);
      await loadAll();
    } finally {
      setBusyId(null);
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
              <div className="text-sm font-semibold">dusk-sub</div>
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

  return (
    <div className="mx-auto max-w-4xl px-4 py-6">
      <header className="mb-5 flex items-center justify-between">
        <div className="flex items-baseline gap-3">
          <h1 className="text-base font-semibold tracking-tight">dusk-sub</h1>
          <span className="text-xs text-muted-foreground">
            {sources.filter((s) => s.enabled !== 0).length} 源 · {totalNodes} 节点
          </span>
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
        </div>
      </header>

      {settings && (
        <div className="mb-5 flex flex-wrap items-center gap-2 rounded-lg border bg-card px-3 py-2.5">
          <span className="mr-auto text-xs font-medium text-muted-foreground">分发地址</span>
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
              onClick={() => copyText(key, url)}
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
              const pulling = busyId === `src-${src.id}`;
              return (
                <Card key={src.id} className={src.enabled === 0 ? "opacity-60" : undefined}>
                  <CardContent className="flex flex-col gap-3 p-4 sm:flex-row sm:items-center sm:justify-between">
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-medium text-sm">{src.name}</span>
                        {src.prefix && (
                          <Badge variant="outline" className="font-mono text-[11px]">
                            {src.prefix}
                          </Badge>
                        )}
                        <Badge variant="secondary">
                          {src.fetch_mode === "manual"
                            ? "手动"
                            : `自动 · ${Math.round(src.interval_minutes / 60)}h`}
                        </Badge>
                        <Badge variant={src.node_count > 0 ? "success" : "secondary"}>
                          {src.node_count} 节点
                        </Badge>
                        {src.last_error && (
                          <Badge variant="warning" title={src.last_error}>
                            已回退缓存
                          </Badge>
                        )}
                      </div>
                      <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 text-xs text-muted-foreground">
                        <span>更新：{formatRelativeTime(src.last_success_at)}</span>
                        {ui && <span>{ui}</span>}
                        {src.last_error && (
                          <span className="truncate text-destructive">{src.last_error}</span>
                        )}
                      </div>
                    </div>

                    <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                      <Switch
                        checked={src.enabled !== 0}
                        onCheckedChange={async (checked) => {
                          await api.updateSource(src.id, { enabled: checked });
                          await loadAll();
                        }}
                      />
                      {src.fetch_mode === "auto" && (
                        <Button
                          variant="outline"
                          size="sm"
                          disabled={pulling}
                          onClick={() => handlePull(src.id)}
                        >
                          <RefreshCw className={`h-3.5 w-3.5 ${pulling ? "animate-spin" : ""}`} />
                          拉取
                        </Button>
                      )}
                      <Button
                        variant="outline"
                        size="sm"
                        disabled={pulling}
                        onClick={() => setQuickPullSource(src)}
                      >
                        <Link2 className="h-3.5 w-3.5" />
                        临时拉取
                      </Button>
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
            const pulling = busyId === `tpl-${tpl.id}`;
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

        <TabsContent value="logs">
          <Card>
            <div className="divide-y">
              {logs.length === 0 ? (
                <div className="py-10 text-center text-xs text-muted-foreground">暂无日志</div>
              ) : (
                logs.map((log) => (
                  <div
                    key={log.id}
                    className="flex flex-wrap items-center justify-between gap-2 px-4 py-2.5 text-xs"
                  >
                    <div className="flex items-center gap-2">
                      <Badge variant={log.status === "success" ? "success" : "destructive"}>
                        {log.status === "success" ? "成功" : "失败"}
                      </Badge>
                      <span className="font-medium">{log.target_name}</span>
                      <span className="text-muted-foreground">{log.message}</span>
                    </div>
                    <span className="text-muted-foreground">
                      {formatRelativeTime(log.created_at)}
                    </span>
                  </div>
                ))
              )}
            </div>
          </Card>
        </TabsContent>

        <TabsContent value="settings">
          <Card>
            <CardContent className="grid gap-4 p-4">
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

              <div className="flex items-center justify-between">
                <Label>节点去重</Label>
                <Switch checked={dedupEnabled} onCheckedChange={setDedupEnabled} />
              </div>

              <div className="flex justify-end">
                <Button
                  size="sm"
                  onClick={async () => {
                    const next = await api.updateSettings({
                      global_exclude_regex: globalRegex,
                      dedup_enabled: dedupEnabled,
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
