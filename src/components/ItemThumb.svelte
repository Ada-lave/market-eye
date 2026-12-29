<script lang="ts">
  interface Props {
    src?: string | null;
    alt: string;
    size?: number;
  }

  let { src = "", alt, size = 30 }: Props = $props();
  let broken = $state(false);

  $effect(() => {
    void src;
    broken = false;
  });
</script>

{#if src && !broken}
  <span class="thumb" style={`width: ${size}px; height: ${size}px;`}>
    <img {src} {alt} loading="lazy" onerror={() => (broken = true)} />
  </span>
{/if}

<style>
  .thumb {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: 6px;
    background: var(--bg);
    border: 1px solid var(--border);
    padding: 2px;
    overflow: hidden;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    display: block;
  }
</style>
