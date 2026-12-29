<script lang="ts" module>
  import type { ECharts, EChartsCoreOption } from "echarts/core";
  export type Palette = Record<
    "text" | "muted" | "bg" | "elevated" | "border" | "borderStrong" | "positive" | "negative" | "gold" | "info",
    string
  >;
  export type Options = (colors: Palette) => EChartsCoreOption;
</script>

<script lang="ts">
  import { onMount } from "svelte";

  let { options, height, select }: {
    options: Options;
    height: string;
    select?: (id: string) => void;
  } = $props();

  let host: HTMLDivElement;
  let chart = $state.raw<ECharts>();
  let failed = $state(false);

  onMount(() => {
    let disposed = false;
    const observer = new ResizeObserver(() => chart?.resize());
    const visible = new IntersectionObserver(([entry]) => {
      if (!entry.isIntersecting) return;
      visible.disconnect();
      import("../lib/charts")
        .then(({ init }) => {
          if (disposed) return;
          chart = init(host);
          chart.on("click", ({ data }) => {
            const id = (data as { id?: string })?.id;
            if (id) select?.(id);
          });
          observer.observe(host);
        })
        .catch(() => (failed = true));
    });
    visible.observe(host);
    return () => {
      disposed = true;
      visible.disconnect();
      observer.disconnect();
      chart?.dispose();
    };
  });

  $effect(() => {
    if (!chart) return;
    const style = getComputedStyle(host);
    const css = (key: string) => style.getPropertyValue("--" + key).trim();
    const palette: Palette = {
      text: css("text") || "#e8eaed",
      muted: css("text-muted") || "#9aa0a6",
      bg: css("bg") || "#0f1115",
      elevated: css("bg-elevated") || "#181b22",
      border: css("border") || "rgba(255,255,255,0.08)",
      borderStrong: css("border-strong") || "rgba(255,255,255,0.16)",
      positive: css("positive") || "#4ade80",
      negative: css("negative") || "#f87171",
      gold: css("gold") || "#eab308",
      info: css("info") || "#60a5fa",
    };
    const next = options(palette) as Record<string, unknown>;
    const tooltip =
      next.tooltip && typeof next.tooltip === "object"
        ? {
            backgroundColor: palette.elevated,
            borderColor: palette.borderStrong,
            borderWidth: 1,
            textStyle: { color: palette.text, fontSize: 12 },
            ...(next.tooltip as Record<string, unknown>),
          }
        : next.tooltip;
    chart.setOption(
      {
        animation: false,
        textStyle: { color: palette.text, fontFamily: css("font-sans") },
        ...next,
        ...(tooltip !== undefined ? { tooltip } : {}),
      },
      { notMerge: true },
    );
  });
</script>

<div bind:this={host} style:height style="width:100%;min-width:0">
  {#if failed}<span class="muted">Не удалось загрузить график</span>{/if}
</div>
