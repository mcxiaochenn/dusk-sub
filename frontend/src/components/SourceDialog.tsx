import { useEffect, useState } from "react";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label, Switch } from "@/components/ui/controls";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { Source, SourceInput } from "@/lib/api";

const UA_PRESETS = [
  { label: "FlClash", value: "FlClash/v0.8.91 clash-verge Platform/windows" },
  { label: "Clash Verge Rev", value: "clash-verge/v2.2.3" },
  { label: "Clash Party", value: "mihomo.party/v1.7.0 (clash.meta)" },
  { label: "Mihomo", value: "clash.meta" },
  { label: "Loon", value: "Loon/790 CFNetwork/1496.0.7 Darwin/23.5.0" },
  { label: "Shadowrocket", value: "Shadowrocket/2420 CFNetwork/1496.0.7 Darwin/23.5.0" },
  { label: "Surge", value: "Surge/3096 CFNetwork/1496.0.7 Darwin/23.5.0" },
  { label: "v2rayN", value: "v2rayN/7.10.0" },
] as const;

const CUSTOM_UA = "__custom__";

interface Props {
  open: boolean;
  onOpenChange: (v: boolean) => void;
  initial?: Source | null;
  onSubmit: (data: SourceInput) => Promise<void>;
}

export function SourceDialog({ open, onOpenChange, initial, onSubmit }: Props) {
  const [name, setName] = useState("");
  const [prefix, setPrefix] = useState("");
  const [url, setUrl] = useState("");
  const [mode, setMode] = useState<"auto" | "manual">("auto");
  const [intervalHours, setIntervalHours] = useState("12");
  const [uaPreset, setUaPreset] = useState<string>(UA_PRESETS[0].value);
  const [customUa, setCustomUa] = useState("");
  const [excludeRegex, setExcludeRegex] = useState("");
  const [enabled, setEnabled] = useState(true);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    if (!open) return;
    if (initial) {
      setName(initial.name);
      setPrefix(initial.prefix);
      setUrl(initial.url);
      setMode(initial.fetch_mode);
      setIntervalHours(String(Math.max(1, Math.round(initial.interval_minutes / 60))));
      const curUa = initial.user_agent || UA_PRESETS[0].value;
      const matched = UA_PRESETS.some((p) => p.value === curUa);
      if (matched) {
        setUaPreset(curUa);
        setCustomUa("");
      } else {
        setUaPreset(CUSTOM_UA);
        setCustomUa(curUa);
      }
      setExcludeRegex(initial.exclude_regex);
      setEnabled(initial.enabled !== 0);
    } else {
      setName("");
      setPrefix("");
      setUrl("");
      setMode("auto");
      setIntervalHours("12");
      setUaPreset(UA_PRESETS[0].value);
      setCustomUa("");
      setExcludeRegex("");
      setEnabled(true);
    }
  }, [open, initial]);

  async function handleSave() {
    const trimmedName = name.trim();
    if (!trimmedName) return;
    if (mode === "auto" && !url.trim()) return;
    const finalPrefix = prefix.trim() ? prefix : `[${trimmedName}] `;
    const finalUa =
      uaPreset === CUSTOM_UA
        ? customUa.trim() || UA_PRESETS[0].value
        : uaPreset;
    setSaving(true);
    try {
      await onSubmit({
        name: trimmedName,
        prefix: finalPrefix,
        url: url.trim(),
        fetch_mode: mode,
        interval_minutes: Math.max(5, (Number(intervalHours) || 12) * 60),
        enabled,
        user_agent: finalUa,
        exclude_regex: excludeRegex.trim(),
      });
      onOpenChange(false);
    } finally {
      setSaving(false);
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{initial ? "编辑订阅源" : "新增订阅源"}</DialogTitle>
        </DialogHeader>

        <div className="grid gap-3">
          <div className="grid grid-cols-2 gap-3">
            <div className="grid gap-1.5">
              <Label>
                名称<span className="ml-0.5 text-destructive">*</span>
              </Label>
              <Input value={name} onChange={(e) => setName(e.target.value)} placeholder="订阅源名称" />
            </div>
            <div className="grid gap-1.5">
              <Label>节点前缀（选填）</Label>
              <Input
                value={prefix}
                onChange={(e) => setPrefix(e.target.value)}
                placeholder={`[${name.trim() || "名称"}] `}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="grid gap-1.5">
              <Label>更新模式</Label>
              <div className="flex gap-1.5">
                <Button
                  type="button"
                  size="sm"
                  variant={mode === "auto" ? "default" : "outline"}
                  className="flex-1"
                  onClick={() => setMode("auto")}
                >
                  自动定时
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant={mode === "manual" ? "default" : "outline"}
                  className="flex-1"
                  onClick={() => setMode("manual")}
                >
                  手动一次性
                </Button>
              </div>
            </div>
            <div className="grid gap-1.5">
              <Label>间隔（小时）</Label>
              <Input
                type="number"
                min={1}
                disabled={mode === "manual"}
                value={intervalHours}
                onChange={(e) => setIntervalHours(e.target.value)}
              />
            </div>
          </div>

          <div className="grid gap-1.5">
            <Label>
              订阅链接
              {mode === "auto" ? (
                <span className="ml-0.5 text-destructive">*</span>
              ) : (
                "（选填）"
              )}
            </Label>
            <Input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder="https://..."
            />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="grid gap-1.5">
              <Label>User-Agent</Label>
              <Select value={uaPreset} onValueChange={setUaPreset}>
                <SelectTrigger>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {UA_PRESETS.map((p) => (
                    <SelectItem key={p.label} value={p.value}>
                      {p.label}
                    </SelectItem>
                  ))}
                  <SelectItem value={CUSTOM_UA}>自定义</SelectItem>
                </SelectContent>
              </Select>
            </div>
            <div className="grid gap-1.5">
              <Label>排除正则（可选）</Label>
              <Input
                value={excludeRegex}
                onChange={(e) => setExcludeRegex(e.target.value)}
                placeholder="测试|过期"
              />
            </div>
          </div>

          {uaPreset === CUSTOM_UA && (
            <div className="grid gap-1.5">
              <Label>自定义 User-Agent</Label>
              <Input
                value={customUa}
                onChange={(e) => setCustomUa(e.target.value)}
                placeholder="输入自定义 User-Agent"
                className="font-mono text-xs"
              />
            </div>
          )}

          <div className="flex items-center justify-between pt-1">
            <Label>启用</Label>
            <Switch checked={enabled} onCheckedChange={setEnabled} />
          </div>
        </div>

        <DialogFooter>
          <Button variant="outline" onClick={() => onOpenChange(false)}>
            取消
          </Button>
          <Button
            onClick={handleSave}
            disabled={saving || !name.trim() || (mode === "auto" && !url.trim())}
          >
            {saving ? "保存中..." : "保存"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
