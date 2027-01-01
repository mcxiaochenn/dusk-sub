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
  const [submitting, setSubmitting] = useState(false);

  async function submit() {
    if (!source) return;
    if (!url.trim() && !raw.trim()) return;
    setSubmitting(true);
    try {
      await onPull(source.id, {
        override_url: url.trim() || undefined,
        raw_content: raw.trim() || undefined,
      });
      setUrl("");
      setRaw("");
      onClose();
    } finally {
      setSubmitting(false);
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
            <Label>或粘贴内容（YAML / Base64 / URI）</Label>
            <Textarea
              value={raw}
              onChange={(e) => setRaw(e.target.value)}
              placeholder="粘贴订阅内容..."
              className="font-mono text-xs"
            />
          </div>
        </div>

        <DialogFooter>
          <Button variant="outline" onClick={onClose}>
            取消
          </Button>
          <Button onClick={submit} disabled={submitting || (!url.trim() && !raw.trim())}>
            {submitting ? "提交中..." : "后台拉取"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
