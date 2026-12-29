<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import OverlayStrip from "./components/OverlayStrip.svelte";
  import { hideRelicOverlay, listenOverlayPayload } from "./lib/desktop";
  import type { OverlayPayload } from "./lib/types";

  let payload = $state<OverlayPayload | null>(null);
  let unlisten: (() => void) | null = null;

  $effect(() => {
    if (!payload?.preview) return;
    const timer = setTimeout(() => void hideRelicOverlay(), 5000);
    return () => clearTimeout(timer);
  });

  onMount(async () => {
    document.documentElement.classList.add("overlay-mode");
    document.body.classList.add("overlay-mode");
    unlisten = await listenOverlayPayload(
      (next) => {
        payload = next;
      },
      () => {
        payload = null;
      },
    );
  });

  onDestroy(() => {
    unlisten?.();
  });
</script>

{#if payload?.preview}
  <div class="frame"><span>{payload.preview} · Область OCR</span></div>
{:else if payload}
  <div class="overlay-canvas" class:bottom={payload.position === "bottom"}>
    <OverlayStrip {payload} />
  </div>
{/if}

<style>
  .frame {
    position: fixed;
    inset: 0;
    border: 3px solid #54edcf;
    background: #54edcf20;
    pointer-events: none;
  }
  .frame span {
    background: #102527;
    color: #a6ffea;
    padding: 3px 8px;
  }

  .overlay-canvas {
    width: 100%;
    height: 100%;
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding: 18px 24px;
    background: transparent;
  }

  .overlay-canvas.bottom {
    align-items: flex-end;
    padding-bottom: 18px;
  }
</style>
