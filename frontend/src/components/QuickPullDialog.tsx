import { useState } from "react";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Button } from "@/components/ui/button";
import { Input, Textarea } from "@/components/ui/input";
import { Label } from "@/components/ui/controls";
import type { Source } from "@/lib/api";

interface Props {
  source: Source | null;
  onClose: () => void;
  onPull: (id: number, body: { override_url?: string; raw_content?: string }) => Promise<void>;
}

export function QuickPullDialog({ source, onClose, onPull }: Props) {
  const [url, setUrl] = useState("");
  const [raw, setRaw] = useState("");
  const [loading, setLoading] = useState(false);

  async function submit() {
    if (!source) return;
    if (!url.trim() && !raw.trim()) return;
    setLoading(true);
    try {
      await onPull(source.id, {
        override_url: url.trim() || undefined,
        raw_content: raw.trim() || undefined,
      });
      setUrl("");
      setRaw("");
      onClose();
    } finally {
      setLoading(false);
    }
  }

  return (
    <Dialog open={!!source} onOpenChange={(v) => !v && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>临时拉取 · {source?.name}</DialogTitle>
        </DialogHeader>

        <div className="grid gap-3">
          <div className="grid gap-1.5">
            <Label>临时链接</Label>
            <Input
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              placeholder="https://..."
            />
          </div>
          <div className="grid gap-1.5">
            <Label>或粘贴节点内容（YAML / Base64 / URI）</Label>
            <Textarea
              value={raw}
              onChange={(e) => setRaw(e.target.value)}
              placeholder="直接粘贴订阅内容..."
              className="font-mono text-xs"
            />
          </div>
        </div>

        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            取消
          </Button>
          <Button onClick={submit} disabled={loading || (!url.trim() && !raw.trim())}>
            {loading ? "拉取中..." : "拉取并缓存"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
