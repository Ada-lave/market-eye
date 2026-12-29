<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import StatusToastCard from "./components/StatusToastCard.svelte";
  import { hideToastWindow, listenToastPush } from "./lib/desktop";
  import type { StatusToastPayload, ToastCorner } from "./lib/types";

  interface ActiveToast {
    id: number;
    tag?: string;
    payload: StatusToastPayload;
  }

  let items = $state<ActiveToast[]>([]);
  let corner = $state<ToastCorner>("top-right");
  let unlisten: (() => void) | null = null;
  let seq = 0;

  onMount(async () => {
    document.documentElement.classList.add("overlay-mode");
    document.body.classList.add("overlay-mode");
    unlisten = await listenToastPush((payload) => {
      corner = payload.corner;
      const id = ++seq;
      const tag = payload.tag;
      const filtered = tag ? items.filter((it) => it.tag !== tag) : items;
      items = [{ id, tag, payload }, ...filtered].slice(0, 3);
      setTimeout(() => {
        items = items.filter((it) => it.id !== id);
        if (items.length === 0) {
          void hideToastWindow();
        }
      }, Math.max(1, payload.durationSeconds) * 1000);
    });
  });

  onDestroy(() => {
    unlisten?.();
  });
</script>

<div class="toast-canvas" class:bottom={corner === "bottom-right"}>
  {#each items as item (item.id)}
    <StatusToastCard
      title={item.payload.title}
      body={item.payload.body}
      tone={item.payload.tone}
      durationSeconds={item.payload.durationSeconds}
    />
  {/each}
</div>

<style>
  .toast-canvas {
    width: 100%;
    height: 100%;
    padding: 14px;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    justify-content: flex-start;
    gap: 8px;
    background: transparent;
  }

  .toast-canvas.bottom {
    justify-content: flex-end;
  }
</style>
