import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function formatRelativeTime(iso: string | null): string {
  if (!iso) return "从未";
  const diffSec = Math.floor((Date.now() - new Date(iso).getTime()) / 1000);
  if (diffSec < 60) return "刚刚";
  if (diffSec < 3600) return `${Math.floor(diffSec / 60)} 分钟前`;
  if (diffSec < 86400) return `${Math.floor(diffSec / 3600)} 小时前`;
  return `${Math.floor(diffSec / 86400)} 天前`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let idx = 0;
  let val = bytes;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx++;
  }
  return `${val.toFixed(1)} ${units[idx]}`;
}

export function parseUserinfo(raw: string): string | null {
  if (!raw) return null;
  const map: Record<string, number> = {};
  for (const part of raw.split(";")) {
    const [k, v] = part.trim().split("=");
    if (k && v) map[k.trim().toLowerCase()] = Number(v.trim());
  }
  const used = (map.upload || 0) + (map.download || 0);
  const total = map.total || 0;
  const parts: string[] = [];
  if (total > 0) parts.push(`${formatBytes(used)} / ${formatBytes(total)}`);
  if (map.expire && map.expire > 0) {
    const d = new Date(map.expire * 1000);
    parts.push(d.toISOString().slice(0, 10));
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}
