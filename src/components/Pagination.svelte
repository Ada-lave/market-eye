<script lang="ts">
  interface Props {
    total: number;
    page: number;
    pageSize: number;
    pageSizeOptions?: number[];
    compact?: boolean;
    onPageChange?: (nextPage: number) => void;
  }

  let {
    total,
    page = $bindable(1),
    pageSize = $bindable(20),
    pageSizeOptions = [10, 20, 50, 100],
    compact = false,
    onPageChange,
  }: Props = $props();

  let totalPages = $derived(Math.max(1, Math.ceil(total / Math.max(1, pageSize))));
  let minOption = $derived(
    pageSizeOptions.length > 0 ? Math.min(...pageSizeOptions) : pageSize,
  );
  let visible = $derived(total > minOption || totalPages > 1);

  $effect(() => {
    if (page > totalPages) {
      page = totalPages;
    } else if (page < 1) {
      page = 1;
    }
  });

  let startIndex = $derived(total === 0 ? 0 : (page - 1) * pageSize + 1);
  let endIndex = $derived(Math.min(total, page * pageSize));

  type PageToken = number | "ellipsis-left" | "ellipsis-right";

  let pageTokens = $derived.by((): PageToken[] => {
    if (totalPages <= 7) {
      return Array.from({ length: totalPages }, (_, i) => i + 1);
    }
    const tokens: PageToken[] = [1];
    const left = Math.max(2, page - 1);
    const right = Math.min(totalPages - 1, page + 1);

    if (left > 2) tokens.push("ellipsis-left");
    for (let p = left; p <= right; p += 1) {
      tokens.push(p);
    }
    if (right < totalPages - 1) tokens.push("ellipsis-right");
    tokens.push(totalPages);
    return tokens;
  });

  function goTo(next: number): void {
    const clamped = Math.max(1, Math.min(totalPages, next));
    if (clamped === page) return;
    page = clamped;
    onPageChange?.(clamped);
  }

  function onSizeChange(event: Event): void {
    const nextSize = Number((event.currentTarget as HTMLSelectElement).value);
    if (!Number.isFinite(nextSize) || nextSize <= 0) return;
    pageSize = nextSize;
    page = 1;
    onPageChange?.(1);
  }
</script>

{#if visible}
  <div class="pagination-bar" class:compact>
    <span class="muted num pagination-info">
      {startIndex}–{endIndex} из {total}
    </span>

    <div class="pagination-controls">
      <label class="page-size-wrap">
        <span class="muted">На стр.</span>
        <select
          class="page-size-select"
          aria-label="Элементов на странице"
          value={String(pageSize)}
          onchange={onSizeChange}
        >
          {#each pageSizeOptions as opt (opt)}
            <option value={String(opt)}>{opt}</option>
          {/each}
        </select>
      </label>

      {#if totalPages > 1}
        <div class="page-nav" role="navigation" aria-label="Страницы">
          <button
            type="button"
            class="sm page-btn"
            disabled={page <= 1}
            title="Предыдущая страница"
            aria-label="Предыдущая страница"
            onclick={() => goTo(page - 1)}
          >
            ‹
          </button>

          {#each pageTokens as token (token)}
            {#if typeof token === "number"}
              <button
                type="button"
                class={`sm page-btn num ${token === page ? "active" : ""}`}
                aria-current={token === page ? "page" : undefined}
                onclick={() => goTo(token)}
              >
                {token}
              </button>
            {:else}
              <span class="page-ellipsis muted">…</span>
            {/if}
          {/each}

          <button
            type="button"
            class="sm page-btn"
            disabled={page >= totalPages}
            title="Следующая страница"
            aria-label="Следующая страница"
            onclick={() => goTo(page + 1)}
          >
            ›
          </button>
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .pagination-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 10px;
    padding: 8px 12px;
    background: var(--bg-elevated);
    border-top: 1px solid var(--border);
    font-size: 12px;
  }

  .pagination-bar.compact {
    padding: 8px 0 0 0;
    margin-top: 8px;
    background: transparent;
  }

  .pagination-info {
    font-size: 11px;
  }

  .pagination-controls {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 10px;
  }

  .page-size-wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 11px;
  }

  .page-size-select {
    padding: 2px 6px;
    font-size: 11px;
    height: 26px;
  }

  .page-nav {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }

  .page-btn {
    min-width: 26px;
    height: 26px;
    padding: 0 6px;
    font-size: 12px;
    background: transparent;
    border-color: transparent;
    color: var(--text-muted);
  }

  .page-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    border-color: var(--border);
    color: var(--text);
  }

  .page-btn.active {
    background: var(--bg-active);
    border-color: var(--border-strong);
    color: var(--text);
    font-weight: 600;
  }

  .page-ellipsis {
    padding: 0 4px;
    font-size: 12px;
    user-select: none;
  }
</style>
