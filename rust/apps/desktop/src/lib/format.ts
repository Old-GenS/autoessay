export function fmtScore(n: number | null | undefined): string {
  return n == null ? "–" : n.toFixed(1);
}

export function fmtTokens(n: number): string {
  if (n < 1000) return String(n);
  if (n < 1_000_000) return `${(n / 1000).toFixed(1)}k`;
  return `${(n / 1_000_000).toFixed(2)}M`;
}

export function fmtElapsed(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(s / 60);
  return m ? `${m} min ${String(s % 60).padStart(2, "0")} s` : `${s} s`;
}

const rtf = new Intl.RelativeTimeFormat(undefined, { numeric: "auto" });

export function fmtAgo(unix: number | null, now = Date.now()): string {
  if (!unix) return "–";
  const diff = Math.round(unix - now / 1000);
  const abs = Math.abs(diff);
  if (abs < 60) return rtf.format(diff, "second");
  if (abs < 3600) return rtf.format(Math.round(diff / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(diff / 3600), "hour");
  if (abs < 86400 * 30) return rtf.format(Math.round(diff / 86400), "day");
  return new Date(unix * 1000).toLocaleDateString();
}

export const AUDIENCE_LABELS = ["General", "Interested", "Informed", "Specialist", "Expert"];
