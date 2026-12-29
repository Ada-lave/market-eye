export function formatSigned(value: number): string {
  return value >= 0 ? `+${value}` : String(value);
}

export function formatDuration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined) return "—";
  if (seconds < 3600) return `${Math.max(1, Math.round(seconds / 60))} мин.`;
  if (seconds < 48 * 3600) return `${(seconds / 3600).toFixed(1)} ч`;
  return `${(seconds / 86400).toFixed(1)} дн.`;
}

export function formatDate(unixSeconds: number | null | undefined): string {
  if (!unixSeconds) return "—";
  return new Date(unixSeconds * 1000).toLocaleString("ru-RU", {
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatShortDate(unixSeconds: number | null | undefined): string {
  if (!unixSeconds) return "Архив";
  return new Date(unixSeconds * 1000).toLocaleDateString("ru-RU");
}

export function liquidityClass(score: number | null | undefined): "high" | "mid" | "low" | "" {
  if (score === null || score === undefined) return "";
  if (score >= 70) return "high";
  if (score >= 40) return "mid";
  return "low";
}

export function strategyLabel(strategies: string): "all" | "flip" | "arbitrage" {
  if (strategies === "flip") return "flip";
  if (strategies === "arbitrage") return "arbitrage";
  return "all";
}
