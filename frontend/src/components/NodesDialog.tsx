import { Dialog, DialogContent, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Badge } from "@/components/ui/badge";
import type { NodeSummary } from "@/lib/api";

interface Props {
  title: string;
  nodes: NodeSummary[] | null;
  onClose: () => void;
}

export function NodesDialog({ title, nodes, onClose }: Props) {
  return (
    <Dialog open={nodes !== null} onOpenChange={(v) => !v && onClose()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            {title} · {nodes?.length ?? 0} 节点
          </DialogTitle>
        </DialogHeader>
        <div className="max-h-[60vh] overflow-y-auto divide-y rounded-md border">
          {nodes && nodes.length > 0 ? (
            nodes.map((n, idx) => (
              <div key={idx} className="flex items-center justify-between gap-3 px-3 py-2 text-xs">
                <span className="truncate font-medium">{n.name}</span>
                <div className="flex shrink-0 items-center gap-2 text-muted-foreground">
                  <span className="font-mono">
                    {n.server}:{n.port}
                  </span>
                  <Badge variant="secondary" className="uppercase text-[10px]">
                    {n.type}
                  </Badge>
                </div>
              </div>
            ))
          ) : (
            <div className="p-6 text-center text-xs text-muted-foreground">暂无缓存节点</div>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
